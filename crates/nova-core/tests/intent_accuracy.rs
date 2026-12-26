#![allow(clippy::unwrap_used)]
use std::time::Instant;

use nova_core::lang::in_english_letters;
use nova_core::nlu::{FileKind, FileQuery, Intent, PowerAction, apps::AppIndex, is_murmur, parse};

fn file(q: &FileQuery) -> String {
    let kind = match q.kind {
        None => "",
        Some(FileKind::Pdf) => "pdf",
        Some(FileKind::Image) => "image",
        Some(FileKind::Video) => "video",
        Some(FileKind::Audio) => "audio",
        Some(FileKind::Document) => "document",
        Some(FileKind::Spreadsheet) => "spreadsheet",
        Some(FileKind::Presentation) => "presentation",
        Some(FileKind::Archive) => "archive",
        Some(FileKind::Code) => "code",
        Some(FileKind::Folder) => "folder",
    };
    format!("{}/{kind}/{}", q.words, if q.newest { "newest" } else { "" })
}

fn label(i: &Intent) -> (&'static str, String) {
    let none = String::new();
    match i {
        Intent::Open(a) => ("open", a.id.clone()),
        Intent::Close(a) => ("close", a.id.clone()),
        Intent::UnknownTarget { name } => ("unknown", name.clone()),
        Intent::VolumeUp => ("volume_up", none),
        Intent::VolumeDown => ("volume_down", none),
        Intent::Mute => ("mute", none),
        Intent::Screenshot => ("screenshot", none),
        Intent::Lock => ("lock", none),
        Intent::Remember(f) => ("remember", f.clone()),
        Intent::Recall => ("recall", none),
        Intent::Forget(f) => ("forget", f.clone()),
        Intent::Teach { name, steps } => ("teach", format!("{name}|{}", steps.join(";"))),
        Intent::Play(q) => ("play", q.clone().unwrap_or_default()),
        Intent::Search(q) => ("search", q.clone()),
        Intent::Pause => ("pause", none),
        Intent::Resume => ("resume", none),
        Intent::Next => ("next", none),
        Intent::Previous => ("prev", none),
        Intent::Time => ("time", none),
        Intent::Date => ("date", none),
        Intent::DateTime => ("datetime", none),
        Intent::SetVolume(n) => ("set_volume", n.to_string()),
        Intent::BrightnessUp => ("brightness_up", none),
        Intent::BrightnessDown => ("brightness_down", none),
        Intent::SetBrightness(n) => ("set_brightness", n.to_string()),
        Intent::SystemStatus => ("system_status", none),
        Intent::Power(PowerAction::Shutdown) => ("power", "shutdown".into()),
        Intent::Power(PowerAction::Restart) => ("power", "restart".into()),
        Intent::Power(PowerAction::Sleep) => ("power", "sleep".into()),
        Intent::ShowDesktop => ("show_desktop", none),
        Intent::FindFile(q) => ("find_file", file(q)),
        Intent::OpenFile(q) => ("open_file", file(q)),
        Intent::ReadFile(q) => ("read_file", file(q)),
        Intent::OpenResult(n) => ("open_result", n.to_string()),
        Intent::Calculate { result, .. } => ("calculate", result.clone()),
        Intent::Weather(place) => ("weather", place.clone().unwrap_or_default()),
        Intent::StopTalking => ("stop_talking", none),
        Intent::Yes => ("yes", none),
        Intent::No => ("no", none),
        Intent::Chat => ("chat", none),
    }
}

fn label_before_weather(i: &Intent) -> (&'static str, String) {
    if let Intent::Weather(_) = i { ("chat", String::new()) } else { label(i) }
}

fn score(name: &str, data: &str, label: fn(&Intent) -> (&'static str, String)) -> f64 {
    let apps = AppIndex::default();
    let (mut ok, mut n) = (0, 0);
    for line in data.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut f = line.split('\t');
        let (text, intent, arg) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
        let (gi, ga) = label(&parse(text, &apps));
        n += 1;
        if gi == intent && ga.eq_ignore_ascii_case(arg) {
            ok += 1;
        } else {
            println!("  MISS {text:?}: want {intent}/{arg} got {gi}/{ga}");
        }
    }
    let acc = f64::from(ok) / f64::from(n);
    println!("{name}: {ok}/{n} = {:.1}%", acc * 100.0);
    acc
}

#[test]
fn dev_set() {
    assert!(score("dev", include_str!("fixtures/intents_dev.tsv"), label_before_weather) >= 0.95);
}

#[test]
fn holdout_set() {
    assert!(score("holdout", include_str!("fixtures/intents_holdout.tsv"), label_before_weather) >= 0.85);
}

#[test]
fn extra_dev_set() {
    assert!(score("extra dev", include_str!("fixtures/intents_extra_dev.tsv"), label) >= 0.98);
}

#[test]
fn extra_holdout_set() {
    assert!(score("extra holdout", include_str!("fixtures/intents_extra_holdout.tsv"), label) >= 0.85);
}

#[test]
fn english_written_in_hindi_letters_is_carried_out() {
    let latin: Vec<String> = include_str!("fixtures/intents_english_in_hindi_letters.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(text, wanted)| format!("{}\t{wanted}", in_english_letters(text).unwrap_or_else(|| text.to_string())))
        .collect();
    assert!(score("english in hindi letters", &latin.join("\n"), label) >= 0.95);
}

struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }
}

#[test]
fn hostile_input_never_panics() {
    let apps = AppIndex::default();
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let fixtures = [
        include_str!("fixtures/intents_dev.tsv"),
        include_str!("fixtures/intents_holdout.tsv"),
        include_str!("fixtures/intents_extra_dev.tsv"),
        include_str!("fixtures/intents_extra_holdout.tsv"),
    ];
    let words: Vec<&str> =
        fixtures.iter().flat_map(|f| f.lines()).filter_map(|l| l.split('\t').next()).flat_map(str::split_whitespace).collect();
    for round in 0..20_000 {
        let text = if round % 2 == 0 {
            (0..random.next(14)).map(|_| words[random.next(words.len())]).collect::<Vec<_>>().join(" ")
        } else {
            let bases = [0x20, 0x20, 0x30, 0x900, 0x2000, 0x1F600, 0x600, 0x300];
            (0..random.next(40)).filter_map(|_| char::from_u32((bases[random.next(bases.len())] + random.next(128)) as u32)).collect()
        };
        parse(&text, &apps);
    }
}

#[test]
fn very_long_input_is_handled() {
    let apps = AppIndex::default();
    for piece in [
        "open ",
        "yaad dilana 5 baje ",
        "5 minute timer ",
        "(",
        "9",
        "1+",
        "-",
        "ka ",
        "क्",
        "pdf dhundo ",
        "todo mein ",
        "add ",
        "\u{200d}",
        "Pune ka mausam ",
    ] {
        let started = Instant::now();
        parse(&piece.repeat(200_000 / piece.len()), &apps);
        assert!(started.elapsed().as_secs() < 5, "{piece:?} took {:?}", started.elapsed());
    }
}

#[test]
fn ordinary_sentences_are_fast() {
    let apps = AppIndex::default();
    let lines: Vec<&str> = include_str!("fixtures/intents_extra_holdout.tsv").lines().filter_map(|l| l.split('\t').next()).collect();
    for l in &lines {
        parse(l, &apps);
    }
    let started = Instant::now();
    for _ in 0..20 {
        for l in &lines {
            parse(l, &apps);
        }
    }
    let each = started.elapsed().as_micros() as f64 / (20 * lines.len()) as f64;
    println!("{each:.1} us per sentence");
    assert!(each < 1_000.0, "{each} us per sentence");
}

#[test]
fn murmurs_are_not_commands() {
    for text in ["Yeah", "Thik hai, ok", "haan", "हाँ ठीक है", "Hmm.", "ok ok", "accha", "..."] {
        assert!(is_murmur(text), "{text}");
    }
    for text in ["Chrome kholo", "volume kam karo", "what time is it", "ok open notepad", "gaana roko"] {
        assert!(!is_murmur(text), "{text}");
    }
}
