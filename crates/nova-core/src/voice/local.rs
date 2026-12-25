use std::path::Path;

use anyhow::{Context, Result, ensure};
use ort::session::Session;
use ort::value::Tensor;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use super::figures::spell_hindi;
use super::speaker::Sound;
use crate::onnx;
use crate::persona::Gender;

const STEPS: usize = 6;
const SPEED: f32 = 1.08;
const FEMALE: &str = "F1.json";
const MALE: &str = "M1.json";

struct Shaped {
    shape: Vec<i64>,
    data: Vec<f32>,
}

struct Style {
    timbre: Shaped,
    pace: Shaped,
}

pub struct LocalVoice {
    pace: Session,
    reader: Session,
    painter: Session,
    vocoder: Session,
    letters: Vec<i64>,
    male: Style,
    female: Style,
    rate: u32,
    chunk: usize,
    depth: usize,
    seed: u64,
}

fn json(path: &Path) -> Result<Value> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{} is damaged", path.display()))
}

fn flatten(value: &Value, out: &mut Vec<f32>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| flatten(item, out)),
        value => out.push(value.as_f64().unwrap_or(0.0) as f32),
    }
}

fn shaped(value: &Value) -> Result<Shaped> {
    let shape: Vec<i64> = value["dims"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
    let mut data = Vec::new();
    flatten(&value["data"], &mut data);
    ensure!(!data.is_empty() && shape.iter().product::<i64>() == data.len() as i64, "the voice style is damaged");
    Ok(Shaped { shape, data })
}

fn style(path: &Path) -> Result<Style> {
    let style = json(path)?;
    Ok(Style { timbre: shaped(&style["style_ttl"])?, pace: shaped(&style["style_dp"])? })
}

impl Shaped {
    fn tensor(&self) -> Result<Tensor<f32>> {
        Ok(Tensor::from_array((self.shape.clone(), self.data.clone()))?)
    }
}

fn ones(n: usize) -> Result<Tensor<f32>> {
    Ok(Tensor::from_array(([1usize, 1, n], vec![1.0f32; n]))?)
}

fn one(value: f32) -> Result<Tensor<f32>> {
    Ok(Tensor::from_array(([1usize], vec![value]))?)
}

impl LocalVoice {
    pub fn load(dir: &Path) -> Result<Self> {
        let config = json(&dir.join("tts.json"))?;
        let number = |a: &str, b: &str| config[a][b].as_u64().map(|n| n as usize).with_context(|| format!("tts.json has no {b}"));
        let squeeze = number("ttl", "chunk_compress_factor")?;
        let letters: Vec<i64> =
            json(&dir.join("unicode_indexer.json"))?.as_array().into_iter().flatten().map(|v| v.as_i64().unwrap_or(-1)).collect();
        let open = |name: &str| onnx::open(&dir.join(name));
        let ((pace, reader), (painter, vocoder)) = std::thread::scope(|s| {
            let first = s.spawn(|| (open("duration_predictor.onnx"), open("text_encoder.onnx")));
            let second = s.spawn(|| open("vocoder.onnx"));
            let painter = open("vector_estimator.onnx");
            let lost = || anyhow::anyhow!("the voice model did not load");
            let first = first.join().map_err(|_| lost())?;
            anyhow::Ok((first, (painter, second.join().map_err(|_| lost())?)))
        })?;
        Ok(Self {
            pace: pace?,
            reader: reader?,
            painter: painter?,
            vocoder: vocoder?,
            letters,
            male: style(&dir.join(MALE))?,
            female: style(&dir.join(FEMALE))?,
            rate: number("ae", "sample_rate")? as u32,
            chunk: number("ae", "base_chunk_size")? * squeeze,
            depth: number("ttl", "latent_dim")? * squeeze,
            seed: 0x9E37_79B9_7F4A_7C15,
        })
    }

    pub fn say(&mut self, text: &str, hindi: bool, gender: Gender) -> Result<Sound> {
        let text = if hindi { spell_hindi(text) } else { text.to_string() };
        let ids = self.read(&text, if hindi { "hi" } else { "en" });
        ensure!(ids.len() > 10, "nothing to read");
        let style = if gender == Gender::Male { &self.male } else { &self.female };
        let count = ids.len();
        let ids = Tensor::from_array(([1usize, count], ids))?;
        let seconds = {
            let out =
                self.pace.run(ort::inputs!["text_ids" => ids.clone(), "style_dp" => style.pace.tensor()?, "text_mask" => ones(count)?])?;
            let (_, duration) = out[0].try_extract_tensor::<f32>()?;
            duration.first().copied().unwrap_or(0.0) / SPEED
        };
        ensure!((0.05..90.0).contains(&seconds), "the voice model gave no usable length");
        let (shape, meaning) = {
            let out =
                self.reader.run(ort::inputs!["text_ids" => ids, "style_ttl" => style.timbre.tensor()?, "text_mask" => ones(count)?])?;
            let (shape, data) = out[0].try_extract_tensor::<f32>()?;
            (shape.to_vec(), data.to_vec())
        };
        let samples = (seconds * self.rate as f32) as usize;
        let length = samples.div_ceil(self.chunk).max(1);
        let size = [1usize, self.depth, length];
        let mut picture = noise(&mut self.seed, self.depth * length);
        let meaning = Tensor::from_array((shape, meaning))?;
        for step in 0..STEPS {
            let out = self.painter.run(ort::inputs![
                "noisy_latent" => Tensor::from_array((size, picture))?,
                "text_emb" => meaning.clone(),
                "style_ttl" => style.timbre.tensor()?,
                "text_mask" => ones(count)?,
                "latent_mask" => ones(length)?,
                "current_step" => one(step as f32)?,
                "total_step" => one(STEPS as f32)?,
            ])?;
            picture = out[0].try_extract_tensor::<f32>()?.1.to_vec();
        }
        let out = self.vocoder.run(ort::inputs!["latent" => Tensor::from_array((size, picture))?])?;
        let (_, wave) = out[0].try_extract_tensor::<f32>()?;
        Ok(Sound { samples: wave[..samples.min(wave.len())].to_vec(), rate: self.rate, channels: 1 })
    }

    fn read(&self, text: &str, language: &str) -> Vec<i64> {
        let mut text: String = text.nfkd().map(|c| if c == '।' { '.' } else { c }).collect();
        if !text.trim_end().ends_with(['.', '!', '?', ',', ';', ':']) {
            text.push('.');
        }
        format!("<{language}>{}</{language}>", text.trim())
            .chars()
            .filter_map(|c| self.letters.get(c as usize).copied().filter(|id| *id >= 0))
            .collect()
    }
}

fn noise(seed: &mut u64, n: usize) -> Vec<f32> {
    let mut uniform = || {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        ((*seed >> 11) as f64 / (1u64 << 53) as f64).max(1e-12)
    };
    (0..n).map(|_| ((-2.0 * uniform().ln()).sqrt() * (std::f64::consts::TAU * uniform()).cos()) as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_normal() {
        let mut seed = 7;
        let n = noise(&mut seed, 40_000);
        let mean = n.iter().sum::<f32>() / n.len() as f32;
        let spread = (n.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n.len() as f32).sqrt();
        assert!(mean.abs() < 0.03 && (spread - 1.0).abs() < 0.03, "{mean} {spread}");
    }
}
