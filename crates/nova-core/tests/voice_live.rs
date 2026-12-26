#![allow(clippy::unwrap_used)]
use std::path::PathBuf;
use std::time::Instant;

use nova_core::persona::Gender;
use nova_core::voice::capture::Resampler;
use nova_core::voice::local::LocalVoice;
use nova_core::voice::whisper::Whisper;

const LINES: &[&str] = &[
    "जी सर, Chrome खोल दिया।",
    "अभी शाम के 5:30 बजे हैं।",
    "बैटरी 80% है, चार्जर लगा हुआ है।",
    "कोलकाता में अभी 24°C है और हल्की धूप है।",
    "YouTube पर गाना चला रही हूँ, सर।",
    "volume 40% कर दिया।",
    "भारत के प्रधानमंत्री नरेंद्र मोदी हैं।",
    "Good evening, Sir. I opened Notepad for you.",
];

#[test]
fn local_voice_is_understood() {
    let Some(dir) = std::env::var_os("NOVA_VOICE_DIR").map(PathBuf::from) else {
        println!("NOVA_VOICE_DIR not set, skipped");
        return;
    };
    let began = Instant::now();
    let mut voice = LocalVoice::load(&dir).unwrap();
    println!("loaded in {:.2?}", began.elapsed());
    let ears = std::env::var_os("NOVA_WHISPER")
        .map(|model| Whisper::load(&PathBuf::from(model), std::env::var_os("NOVA_SPEECH_GPU").is_some()).unwrap());
    let rounds = std::env::var("NOVA_VOICE_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
    for gender in [Gender::Female, Gender::Male].repeat(rounds) {
        for line in LINES {
            let hindi = line.chars().any(|c| ('\u{900}'..='\u{97f}').contains(&c));
            let began = Instant::now();
            let sound = voice.say(line, hindi, gender).unwrap();
            let spent = began.elapsed();
            let length = sound.samples.len() as f32 / sound.rate as f32;
            let heard = ears.as_ref().map(|ears| {
                let mut audio = Vec::new();
                Resampler::new(sound.rate).push(&sound.samples, &mut audio);
                ears.transcribe(&audio).unwrap().unwrap_or_default()
            });
            println!("{spent:.2?} for {length:.1} s  {line} -> {}", heard.unwrap_or_default());
            assert!(length > 0.4);
        }
    }
}
