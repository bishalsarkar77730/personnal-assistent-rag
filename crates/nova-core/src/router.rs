use std::path::Path;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::config::{load_json, save_json};
use crate::embed::Embedder;

pub const CLASSES: [&str; 3] = ["chat", "system", "knowledge"];
const E: usize = 3;
const RANK: usize = 4;
const HIDDEN: usize = 32;
const EPOCHS: usize = 120;
const LEARNING_RATE: f32 = 0.004;
const WEIGHT_DECAY: f32 = 0.05;
const INPUT_NOISE: f32 = 0.03;
const GATE_WEIGHT: f32 = 2.0;
const MIN_ACCURACY: f32 = 0.75;

static DATA: &str = include_str!("../data/router.tsv");

#[derive(Debug, Clone, Serialize)]
pub struct Epoch {
    pub epoch: usize,
    pub epochs: usize,
    pub train_loss: f32,
    pub val_loss: f32,
    pub val_accuracy: f32,
    pub experts: [f32; E],
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Router {
    embedder: String,
    dim: usize,
    params: Vec<f32>,
    pub accuracy: f32,
    pub examples: usize,
}

struct Offsets {
    b: usize,
    gate: usize,
    cls: usize,
    bias: usize,
    end: usize,
}

fn offsets(dim: usize) -> Offsets {
    let b = E * dim * RANK;
    let gate = b + E * RANK * HIDDEN;
    let cls = gate + dim * E;
    let bias = cls + HIDDEN * E;
    Offsets { b, gate, cls, bias, end: bias + E }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn signed(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

struct Pass {
    h: [f32; HIDDEN],
    gate: [f32; E],
    probs: [f32; E],
    low: [[f32; RANK]; E],
    expert: [[f32; HIDDEN]; E],
}

fn softmax(z: [f32; E]) -> [f32; E] {
    let m = z.iter().copied().fold(f32::MIN, f32::max);
    let e = z.map(|v| (v - m).exp());
    let s: f32 = e.iter().sum();
    e.map(|v| v / s)
}

fn backbone(x: &[f32]) -> [f32; HIDDEN] {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut h = [0.0; HIDDEN];
    for v in x {
        for out in &mut h {
            *out += v * rng.signed();
        }
    }
    h
}

fn forward(p: &[f32], x: &[f32], base: &[f32; HIDDEN]) -> Pass {
    let dim = x.len();
    let o = offsets(dim);
    let mut pass = Pass { h: *base, gate: [0.0; E], probs: [0.0; E], low: [[0.0; RANK]; E], expert: [[0.0; HIDDEN]; E] };
    let mut z = [0.0; E];
    for (j, v) in x.iter().enumerate() {
        for i in 0..E {
            z[i] += v * p[o.gate + j * E + i];
            for r in 0..RANK {
                pass.low[i][r] += v * p[(i * dim + j) * RANK + r];
            }
        }
    }
    pass.gate = softmax(z);
    for i in 0..E {
        for r in 0..RANK {
            for k in 0..HIDDEN {
                pass.expert[i][k] += pass.low[i][r] * p[o.b + (i * RANK + r) * HIDDEN + k];
            }
        }
        for k in 0..HIDDEN {
            pass.h[k] += pass.gate[i] * pass.expert[i][k];
        }
    }
    let mut logits = [0.0; E];
    for c in 0..E {
        logits[c] = p[o.bias + c] + (0..HIDDEN).map(|k| pass.h[k] * p[o.cls + k * E + c]).sum::<f32>();
    }
    pass.probs = softmax(logits);
    pass
}

fn loss_of(pass: &Pass, y: usize) -> f32 {
    let gate: f32 = (0..E).map(|i| (pass.gate[i] - f32::from(i == y)).powi(2)).sum::<f32>() / E as f32;
    -pass.probs[y].max(1e-9).ln() + GATE_WEIGHT * gate
}

fn backward(p: &[f32], x: &[f32], y: usize, pass: &Pass, g: &mut [f32]) {
    let dim = x.len();
    let o = offsets(dim);
    let mut dh = [0.0; HIDDEN];
    for c in 0..E {
        let d = pass.probs[c] - f32::from(c == y);
        g[o.bias + c] += d;
        for (k, slope) in dh.iter_mut().enumerate() {
            g[o.cls + k * E + c] += d * pass.h[k];
            *slope += d * p[o.cls + k * E + c];
        }
    }
    let mut dgate = [0.0; E];
    let mut dlow = [[0.0; RANK]; E];
    for i in 0..E {
        dgate[i] =
            GATE_WEIGHT * 2.0 * (pass.gate[i] - f32::from(i == y)) / E as f32 + (0..HIDDEN).map(|k| dh[k] * pass.expert[i][k]).sum::<f32>();
        for r in 0..RANK {
            for (k, slope) in dh.iter().enumerate() {
                let at = o.b + (i * RANK + r) * HIDDEN + k;
                g[at] += pass.gate[i] * pass.low[i][r] * slope;
                dlow[i][r] += pass.gate[i] * slope * p[at];
            }
        }
    }
    let mean: f32 = (0..E).map(|i| pass.gate[i] * dgate[i]).sum();
    for (j, v) in x.iter().enumerate() {
        for i in 0..E {
            g[o.gate + j * E + i] += v * pass.gate[i] * (dgate[i] - mean);
            for r in 0..RANK {
                g[(i * dim + j) * RANK + r] += v * dlow[i][r];
            }
        }
    }
}

struct Example {
    x: Vec<f32>,
    base: [f32; HIDDEN],
    y: usize,
}

impl Router {
    pub fn load(path: &Path, embedder: &str) -> Option<Self> {
        let r: Self = load_json(path)?;
        (r.embedder == embedder && r.params.len() == offsets(r.dim).end && r.accuracy >= MIN_ACCURACY).then_some(r)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        save_json(path, self)
    }

    pub fn train(e: &dyn Embedder, on_epoch: impl FnMut(&Epoch) -> bool) -> Result<Option<Self>> {
        let rows: Vec<(usize, &str)> = DATA
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .filter_map(|(c, t)| CLASSES.iter().position(|k| *k == c).map(|y| (y, t)))
            .collect();
        let texts: Vec<String> = rows.iter().map(|r| r.1.to_string()).collect();
        let examples: Vec<Example> =
            e.passages(&texts)?.into_iter().zip(&rows).map(|(x, (y, _))| Example { base: backbone(&x), x, y: *y }).collect();
        Self::fit(e.id(), examples, on_epoch)
    }

    fn fit(embedder: &str, mut examples: Vec<Example>, mut on_epoch: impl FnMut(&Epoch) -> bool) -> Result<Option<Self>> {
        ensure!(examples.len() >= 10, "not enough training examples");
        let dim = examples[0].x.len();
        let n_all = examples.len();
        let mut rng = Rng(42);
        for i in (1..examples.len()).rev() {
            examples.swap(i, (rng.next() * (i + 1) as f32) as usize);
        }
        let mut seen = [0; E];
        let (val, train): (Vec<_>, Vec<_>) = examples.into_iter().partition(|e| {
            seen[e.y] += 1;
            seen[e.y] % 5 == 0
        });

        let o = offsets(dim);
        let mut p = vec![0.0; o.end];
        p[..o.b].iter_mut().for_each(|v| *v = rng.signed() * 0.05);
        p[o.gate..o.bias].iter_mut().for_each(|v| *v = rng.signed() * 0.05);
        let (mut m, mut v) = (vec![0.0f32; o.end], vec![0.0f32; o.end]);
        let mut best: Option<(f32, f32, Vec<f32>)> = None;

        for epoch in 1..=EPOCHS {
            let mut g = vec![0.0; o.end];
            let mut train_loss = 0.0;
            for ex in &train {
                let x: Vec<f32> = ex.x.iter().map(|v| v + rng.signed() * INPUT_NOISE).collect();
                let pass = forward(&p, &x, &ex.base);
                train_loss += loss_of(&pass, ex.y);
                backward(&p, &x, ex.y, &pass, &mut g);
            }
            let n = train.len() as f32;
            let (c1, c2) = (1.0 - 0.9f32.powi(epoch as i32), 1.0 - 0.999f32.powi(epoch as i32));
            for i in 0..o.end {
                let gi = g[i] / n;
                m[i] = 0.9 * m[i] + 0.1 * gi;
                v[i] = 0.999 * v[i] + 0.001 * gi * gi;
                p[i] -= LEARNING_RATE * (m[i] / c1 / ((v[i] / c2).sqrt() + 1e-8) + WEIGHT_DECAY * p[i]);
            }

            let (mut val_loss, mut right, mut experts) = (0.0, 0, [0.0; E]);
            for ex in &val {
                let pass = forward(&p, &ex.x, &ex.base);
                val_loss += loss_of(&pass, ex.y);
                right += i32::from(argmax(&pass.probs) == ex.y);
                (0..E).for_each(|i| experts[i] += pass.gate[i] * 100.0 / val.len() as f32);
            }
            val_loss /= val.len() as f32;
            let val_accuracy = right as f32 / val.len() as f32;
            if best.as_ref().is_none_or(|b| val_loss < b.0) {
                best = Some((val_loss, val_accuracy, p.clone()));
            }
            if !on_epoch(&Epoch { epoch, epochs: EPOCHS, train_loss: train_loss / n, val_loss, val_accuracy, experts }) {
                return Ok(None);
            }
        }
        let Some((_, accuracy, params)) = best else { return Ok(None) };
        ensure!(accuracy >= MIN_ACCURACY, "router reached only {:.0}% accuracy and was discarded", accuracy * 100.0);
        Ok(Some(Self { embedder: embedder.into(), dim, params, accuracy, examples: n_all }))
    }

    pub fn classify(&self, x: &[f32]) -> Option<[f32; E]> {
        (x.len() == self.dim).then(|| forward(&self.params, x, &backbone(x)).probs)
    }
}

pub fn argmax(p: &[f32; E]) -> usize {
    (0..E).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analytic_gradient_matches_finite_differences() {
        let dim = 6;
        let mut rng = Rng(7);
        let x: Vec<f32> = (0..dim).map(|_| rng.signed()).collect();
        let base = backbone(&x);
        let mut p: Vec<f32> = (0..offsets(dim).end).map(|_| rng.signed() * 0.3).collect();
        let mut g = vec![0.0; p.len()];
        backward(&p, &x, 1, &forward(&p, &x, &base), &mut g);
        for i in 0..p.len() {
            let (old, h) = (p[i], 1e-2);
            p[i] = old + h;
            let up = loss_of(&forward(&p, &x, &base), 1);
            p[i] = old - h;
            let down = loss_of(&forward(&p, &x, &base), 1);
            p[i] = old;
            let numeric = (up - down) / (2.0 * h);
            assert!((numeric - g[i]).abs() < 0.02 + 0.03 * numeric.abs(), "param {i}: {numeric} vs {}", g[i]);
        }
    }

    #[test]
    fn learns_separable_classes_and_can_be_stopped() {
        let make = || {
            let mut rng = Rng(3);
            (0..60)
                .map(|i| {
                    let y = i % 3;
                    let mut x: Vec<f32> = (0..12).map(|_| rng.signed() * 0.2).collect();
                    x[y] += 1.0;
                    Example { base: backbone(&x), x, y }
                })
                .collect::<Vec<_>>()
        };
        let r = Router::fit("t", make(), |_| true).unwrap().unwrap();
        assert!(r.accuracy > 0.95);
        assert!(Router::fit("t", make(), |e| e.epoch < 3).unwrap().is_none());
    }
}
