use std::f64::consts::PI;
use std::sync::LazyLock;

use nnnoiseless::DenoiseState;

use super::capture::FRAME;

const TIMES: usize = 3;
const REACH: usize = 24;
const LOUDEST: f32 = 32_768.0;

static SPREAD: LazyLock<[[f32; REACH]; TIMES]> = LazyLock::new(|| {
    let mut table = [[0.0; REACH]; TIMES];
    for (phase, row) in table.iter_mut().enumerate() {
        for (i, weight) in row.iter_mut().enumerate() {
            let d = i as f64 - (REACH / 2 - 1) as f64 - phase as f64 / TIMES as f64;
            let sinc = if d.abs() < 1e-9 { 1.0 } else { (PI * d).sin() / (PI * d) };
            *weight = (sinc * (0.5 + 0.5 * (PI * d / (REACH / 2) as f64).cos())) as f32;
        }
    }
    table
});

pub struct HumanEar {
    filter: Box<DenoiseState<'static>>,
    past: Vec<f32>,
}

impl Default for HumanEar {
    fn default() -> Self {
        Self { filter: DenoiseState::new(), past: vec![0.0; REACH - 1] }
    }
}

impl HumanEar {
    pub fn voice(&mut self, frame: &[f32]) -> f32 {
        debug_assert_eq!(frame.len(), FRAME);
        self.past.extend_from_slice(frame);
        let wide: Vec<f32> = self
            .past
            .windows(REACH)
            .flat_map(|near| SPREAD.iter().map(|row| near.iter().zip(row).map(|(s, w)| s * w).sum::<f32>() * LOUDEST))
            .collect();
        self.past.drain(..frame.len());
        let mut unused = [0.0; DenoiseState::FRAME_SIZE];
        wide.as_chunks::<{ DenoiseState::FRAME_SIZE }>()
            .0
            .iter()
            .map(|block| self.filter.process_frame(&mut unused, block))
            .fold(0.0, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use crate::voice::capture::{RATE, Segmenter};

    #[test]
    fn knocking_and_typing_are_not_speech() {
        let mut seed = 7u32;
        let mut hiss = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let samples: Vec<f32> = (0..RATE * 20)
            .map(|i| {
                let since = i % (RATE / 6);
                hiss() * (0.001 + if i > RATE { 0.4 * (-(since as f32) / 400.0).exp() } else { 0.0 })
            })
            .collect();
        let pieces = |mut ears: Segmenter| samples.chunks(441).map(|c| ears.push(c).len()).sum::<usize>();
        assert!(pieces(Segmenter::default()) > 0, "loud enough to be noticed");
        assert_eq!(pieces(Segmenter::for_people()), 0);
    }
}
