pub mod capture;
pub mod echo;

pub mod figures;
pub mod gate;
pub mod human;
pub mod input;
pub mod local;
pub mod owner;
pub mod repair;
pub mod speaker;
pub mod whisper;

pub fn loudness(samples: &[f32]) -> u8 {
    if samples.is_empty() {
        return 0;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    let db = 20.0 * rms.max(1e-6).log10();
    ((db + 50.0) * 2.5).clamp(0.0, 100.0) as u8
}
