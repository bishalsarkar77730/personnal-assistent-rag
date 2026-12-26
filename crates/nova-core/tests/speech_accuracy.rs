#![allow(clippy::unwrap_used)]
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use nova_core::nlu::text::tokenize;
use nova_core::nlu::{Intent, apps::AppIndex, parse};
use nova_core::persona::Gender;
use nova_core::voice::capture::{FRAME, Resampler, Segmenter};
use nova_core::voice::gate::{Heard, WakeGate, calls};
use nova_core::voice::repair::repair;
use nova_core::voice::{speaker::online, whisper::Whisper};
use rodio::Source;

const COMMANDS: &[&str] = &[
    "नोवा, क्रोम खोलो",
    "नोवा, गूगल क्रोम ओपन करो",
    "नोवा, यूट्यूब म्यूजिक ओपन करो",
    "नोवा, नोटपैड बंद करो",
    "नोवा, आवाज़ बढ़ाओ",
    "नोवा, वॉल्यूम कम करो",
    "नोवा, स्क्रीनशॉट लो",
    "नोवा, कोई गाना बजा दो",
    "नोवा, अगला गाना",
    "नोवा, गाना रोको",
    "नोवा, कितने बजे हैं",
    "नोवा, आज कौन सा दिन है",
    "Nova, open chrome",
    "Nova, open calculator",
    "Nova, take a screenshot",
    "Nova, volume badhao",
    "Nova, what time is it",
    "Nova, WhatsApp kholo",
    "नोवा, कैलकुलेटर खोल दो",
    "नोवा, व्हाट्सएप बंद करो",
    "नोवा, सेटिंग्स खोलो",
    "नोवा, वॉल्यूम तेज़ करो",
    "नोवा, आवाज़ धीरे करो",
    "नोवा, पिछला गाना चलाओ",
    "नोवा, ब्राइटनेस कम करो",
    "नोवा, ब्राइटनेस बढ़ा दो",
    "नोवा, टाइम क्या हुआ है",
    "नोवा, आज की तारीख क्या है",
    "नोवा, आज का मौसम कैसा है",
    "नोवा, बैटरी कितनी है",
    "नोवा, स्क्रीनशॉट ले लो",
    "Nova, close notepad",
    "Nova, next song please",
    "Nova, turn down the volume",
    "Nova, what is the date today",
    "Nova, open YouTube",
];

const HOLDOUT: &[&str] = &[
    "नोवा, यूट्यूब खोलो",
    "नोवा, कैलकुलेटर बंद कर दो",
    "नोवा, गूगल क्रोम बंद करो",
    "नोवा, आवाज़ कम कर दो",
    "नोवा, वॉल्यूम बढ़ा दो",
    "नोवा, अगला गाना चलाओ",
    "नोवा, गाना बंद करो",
    "नोवा, समय क्या हुआ है",
    "नोवा, आज क्या तारीख है",
    "नोवा, स्क्रीन की ब्राइटनेस कम कर दो",
    "नोवा, बैटरी कितनी बची है",
    "नोवा, नोटपैड खोल दो",
    "नोवा, सेटिंग्स ओपन करो",
    "नोवा, स्पॉटिफाई खोलो",
    "Nova, open settings",
    "Nova, close chrome",
    "Nova, turn up the volume",
    "Nova, previous song",
    "Nova, what day is it today",
    "Nova, increase the brightness",
    "Nova, open notepad",
];

fn audio(text: &str) -> Vec<f32> {
    let dir = std::env::var("NOVA_AUDIO_CACHE").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    let file = dir.join(format!("nova-{:016x}.mp3", hasher.finish()));
    let bytes = std::fs::read(&file).unwrap_or_else(|_| {
        let b = (0..5)
            .find_map(|n| {
                std::thread::sleep(Duration::from_millis(n * 800));
                online(text, text.chars().any(|c| ('\u{900}'..='\u{97f}').contains(&c)), Gender::Male, Duration::from_secs(12)).ok()
            })
            .expect("online voice unavailable, speech cannot be measured");
        let _ = std::fs::write(&file, &b);
        b
    });
    let source = rodio::Decoder::new(Cursor::new(bytes)).unwrap();
    let (rate, ch) = (source.sample_rate().get(), usize::from(source.channels().get()));
    let mono: Vec<f32> = source.collect::<Vec<f32>>().chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect();
    let mut out = Vec::new();
    Resampler::new(rate).push(&mono, &mut out);
    out
}

fn score(whisper: &Whisper, name: &str, commands: &[&str]) -> usize {
    let apps = AppIndex::default();
    let clips: HashMap<&str, Vec<f32>> = std::thread::scope(|s| {
        let parts: Vec<_> = commands
            .chunks(commands.len().div_ceil(2))
            .map(|p| s.spawn(move || p.iter().map(|c| (*c, audio(c))).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    let (mut ok, mut spent) = (0, Duration::ZERO);
    for c in commands {
        let t = Instant::now();
        let text = whisper.transcribe(&clips[c]).unwrap().unwrap_or_default();
        spent += t.elapsed();
        let want = parse(c.split_once(", ").unwrap().1, &apps);
        assert_ne!(want, Intent::Chat, "{c}");
        let good = match WakeGate::default().hear(&text, Instant::now()) {
            Heard::Command(h) => parse(&repair(&h, &apps), &apps) == want,
            _ => false,
        };
        ok += usize::from(good);
        println!("  {} {c} -> {text}", if good { "ok  " } else { "MISS" });
    }
    println!("{name}: {ok}/{} understood, {:.2?} per command", commands.len(), spent / commands.len() as u32);
    ok
}

#[test]
fn spoken_commands() {
    let Ok(model) = std::env::var("NOVA_WHISPER") else {
        println!("NOVA_WHISPER not set, skipped");
        return;
    };
    let whisper = Whisper::load(&PathBuf::from(&model), std::env::var("NOVA_SPEECH_GPU").is_ok()).unwrap();
    let dev = score(&whisper, "dev", COMMANDS);
    let holdout = score(&whisper, "holdout", HOLDOUT);
    assert!(dev * 100 >= COMMANDS.len() * 85);
    assert!(holdout * 100 >= HOLDOUT.len() * 75);
}

fn close(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], cost);
        }
    }
    row[b.len()] * 3 <= a.len().max(b.len())
}

fn words_heard(wanted: &str, heard: &str) -> (usize, usize) {
    let mut left: Vec<String> = tokenize(heard).into_iter().map(|t| t.key).collect();
    let wanted = tokenize(wanted);
    let found = wanted.iter().filter(|w| left.iter().position(|h| close(&w.key, h)).map(|at| left.remove(at)).is_some()).count();
    (found, wanted.len())
}

#[test]
fn recorded_clips() {
    let (Ok(model), Ok(dir)) = (std::env::var("NOVA_WHISPER"), std::env::var("NOVA_CLIPS")) else {
        println!("NOVA_WHISPER or NOVA_CLIPS not set, skipped");
        return;
    };
    let began = Instant::now();
    let whisper = Whisper::load(&PathBuf::from(&model), std::env::var("NOVA_SPEECH_GPU").is_ok()).unwrap();
    println!("loaded in {:.2?}", began.elapsed());
    let second = std::env::var_os("NOVA_WHISPER_WAKE").map(|model| Whisper::load(&PathBuf::from(model), false).unwrap());
    let mut confirmed = 0;
    let dir = PathBuf::from(dir);
    let apps = AppIndex::default();
    let (mut commands, mut right, mut called, mut found, mut wanted, mut clips) = (0, 0, 0, 0, 0, 0);
    let mut spent = Vec::new();
    let most = std::env::var("NOVA_CLIPS_MAX").ok().and_then(|n| n.parse().ok()).unwrap_or(usize::MAX);
    for line in std::fs::read_to_string(dir.join("index.tsv")).unwrap().lines().take(most) {
        let (file, said) = line.split_once('\t').unwrap();
        let bytes = std::fs::read(dir.join(file)).unwrap();
        let sound = rodio::Decoder::new(Cursor::new(bytes)).unwrap();
        assert_eq!((sound.sample_rate().get(), sound.channels().get()), (16_000, 1), "{file}");
        let samples: Vec<f32> = sound.collect();
        let began = Instant::now();
        let text = whisper.transcribe(&samples).unwrap().unwrap_or_default();
        spent.push(began.elapsed());
        clips += 1;
        let (a, b) = words_heard(said, &text);
        (found, wanted) = (found + a, wanted + b);
        let after = WakeGate::default().hear(&text, Instant::now());
        called += usize::from(!matches!(after, Heard::Ignore));
        let agrees = calls(&text)
            && second.as_ref().is_none_or(|second| {
                let heard = second.transcribe(&samples).unwrap().unwrap_or_default();
                println!("  second: {heard}");
                calls(&heard)
            });
        confirmed += usize::from(agrees);
        let want = parse(said.split_once(", ").map_or(said, |(_, command)| command), &apps);
        let mut mark = "    ";
        if want != Intent::Chat {
            commands += 1;
            let good = matches!(&after, Heard::Command(h) if parse(&repair(h, &apps), &apps) == want);
            right += usize::from(good);
            mark = if good { "ok  " } else { "MISS" };
        }
        println!("  {mark} {a}/{b} {said} -> {text}");
    }
    spent.sort();
    println!(
        "{right}/{commands} commands, {called}/{clips} called, {confirmed} confirmed, {found}/{wanted} words, middle {:.2?}, slowest {:.2?}",
        spent[spent.len() / 2],
        spent[spent.len() - 1]
    );
}

#[test]
fn noisy_room() {
    let (Ok(model), Ok(dir)) = (std::env::var("NOVA_WHISPER"), std::env::var("NOVA_ROOM")) else {
        println!("NOVA_WHISPER or NOVA_ROOM not set, skipped");
        return;
    };
    let whisper = Whisper::load(&PathBuf::from(&model), std::env::var("NOVA_SPEECH_GPU").is_ok()).unwrap();
    whisper.warm();
    let dir = PathBuf::from(dir);
    let apps = AppIndex::default();
    let only = std::env::var("NOVA_ROOM_KINDS").unwrap_or_else(|_| "quiet fan typing sounds chatter".into());
    let ways = std::env::var("NOVA_WAYS").unwrap_or_else(|_| "loud people".into());
    for kind in only.split(' ') {
        let sound = rodio::Decoder::new(Cursor::new(std::fs::read(dir.join(format!("{kind}.wav"))).unwrap())).unwrap();
        let samples: Vec<f32> = sound.collect();
        let said: Vec<(f32, f32, String)> = std::fs::read_to_string(dir.join(format!("{kind}.tsv")))
            .unwrap()
            .lines()
            .map(|l| {
                let mut f = l.split('\t');
                (f.next().unwrap().parse().unwrap(), f.next().unwrap().parse().unwrap(), f.next().unwrap().to_string())
            })
            .collect();
        for way in ways.split(' ') {
            let mut segmenter = if way == "people" { Segmenter::for_people() } else { Segmenter::default() };
            let mut found: Vec<(f32, Vec<f32>)> = Vec::new();
            if way == "exact" {
                let cut = |a: f32, b: f32| samples[((a - 0.4).max(0.0) * 16_000.0) as usize..((b + 0.5) * 16_000.0) as usize].to_vec();
                found.extend(said.iter().map(|(a, b, _)| (b + 0.5, cut(*a, *b))));
            }
            let began = Instant::now();
            for (i, chunk) in samples.chunks(FRAME).enumerate() {
                let now = (i + 1) as f32 * 0.02;
                if way != "exact" {
                    found.extend(segmenter.push(chunk).into_iter().map(|s| (now, s)));
                }
            }
            let cost = began.elapsed().as_secs_f32() / (samples.len() as f32 / 16_000.0) * 100.0;
            let heard: Vec<(f32, f32, String)> = found
                .iter()
                .map(|(at, s)| (at - s.len() as f32 / 16_000.0, *at, whisper.transcribe(s).unwrap().unwrap_or_default()))
                .collect();
            let (mut right, mut asked, mut waits) = (0, 0, Vec::new());
            for (from, to, text) in &said {
                let want = parse(text.split_once(", ").map_or(text.as_str(), |(_, c)| c), &apps);
                let mine: Vec<_> = heard.iter().filter(|(a, b, _)| a < to && b > from).collect();
                if let Some((_, b, _)) = mine.last() {
                    waits.push(b - to);
                }
                let words: Vec<&str> = mine.iter().map(|(_, _, t)| t.as_str()).collect();
                println!("    {text} -> {}", words.join(" / "));
                if want == Intent::Chat {
                    continue;
                }
                asked += 1;
                right += usize::from(mine.iter().any(|(_, _, t)| {
                    matches!(WakeGate::default().hear(t, Instant::now()), Heard::Command(h) if parse(&repair(&h, &apps), &apps) == want)
                }));
            }
            let extra = heard.iter().filter(|(a, b, _)| !said.iter().any(|(from, to, _)| a < to && b > from)).count();
            let sent: f32 = found.iter().map(|(_, s)| s.len() as f32 / 16_000.0).sum();
            waits.sort_by(f32::total_cmp);
            println!(
                "{kind:8} {way:6} {right}/{asked} right, wait middle {:.2} worst {:.2} s, {} parts, {extra} only noise, {sent:.0} s sent, {cost:.2}% of one core",
                waits.get(waits.len() / 2).unwrap_or(&f32::NAN),
                waits.last().unwrap_or(&f32::NAN),
                found.len()
            );
        }
    }
}
