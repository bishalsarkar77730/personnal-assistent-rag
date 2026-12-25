use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, DirEntry, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::os::windows::fs::MetadataExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use flate2::read::ZlibDecoder;
use quick_xml::events::Event;
use serde::Serialize;
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Videos,
    SHOpenFolderAndSelectItems,
};
use windows::core::{GUID, HSTRING};

use crate::guard;
use crate::nlu::text::{fold, is_devanagari, transliterate, within_distance};
use crate::nlu::{FileKind, FileQuery};
use crate::system::{ComScope, ItemIdList, ShellTarget, explain_open, known_folder, shell_open};

const SEARCH_BUDGET: Duration = Duration::from_secs(12);
const STRONG_MATCH: f32 = 0.8;
const WEAKEST_MATCH: f32 = 0.45;
const MAX_WAITING_FOLDERS: usize = 20_000;
const MAX_INPUT_BYTES: u64 = 20 << 20;
const MAX_TEXT_CHARS: usize = 60_000;
const MAX_DOCX_XML_BYTES: u64 = 16 << 20;
const MAX_PDF_STREAM_BYTES: u64 = 32 << 20;
const MAX_PDF_TOTAL_BYTES: u64 = 96 << 20;
const MAX_PDF_OBJECT_BYTES: u64 = 16 << 20;
const MAX_PDF_LZW_BYTES: usize = 64 << 10;
const PDF_TIME: Duration = Duration::from_secs(20);
const PDF_STACK_BYTES: usize = 32 << 20;
const FEWEST_PDF_LETTERS: usize = 12;
const DRIVE_FIXED: u32 = 3;
const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const CUT_NOTE: &str = "\n\n[The file is longer; only the beginning was read.]";

const KIND_EXTENSIONS: &[(FileKind, &str)] = &[
    (FileKind::Pdf, "pdf"),
    (FileKind::Image, "jpg jpeg png gif bmp webp tif tiff heic heif avif jfif svg ico psd dng cr2 nef arw"),
    (FileKind::Video, "mp4 mkv avi mov wmv flv webm m4v mpg mpeg 3gp"),
    (FileKind::Audio, "mp3 wav flac aac ogg oga m4a wma opus amr"),
    (FileKind::Document, "doc docx docm odt rtf txt text md markdown tex epub log"),
    (FileKind::Spreadsheet, "xls xlsx xlsm xlsb ods csv tsv"),
    (FileKind::Presentation, "ppt pptx pptm pps ppsx odp"),
    (FileKind::Archive, "zip rar 7z tar gz tgz bz2 xz zst"),
    (
        FileKind::Code,
        "rs py pyw ipynb js mjs cjs ts tsx jsx java kt kts c h cc cpp hpp cs go rb php swift dart scala lua r jl html htm css scss \
         sass less json jsonc xml yaml yml toml sql sh bash bat cmd ps1 vue svelte graphql proto",
    ),
];

const OPENABLE: &str = "pdf jpg jpeg png gif bmp webp tif tiff heic heif avif jfif svg ico psd dng cr2 nef arw \
    mp4 mkv avi mov wmv flv webm m4v mpg mpeg 3gp mp3 wav flac aac ogg oga m4a wma opus amr \
    doc docx odt rtf txt text md markdown tex epub log xls xlsx ods csv tsv ppt pptx pps ppsx odp \
    zip rar 7z tar gz tgz bz2 xz zst \
    rs ipynb ts tsx java kt c h cc cpp hpp cs go swift dart scala html htm css scss sass less json jsonc xml yaml yml toml sql \
    vue svelte graphql proto";

const READABLE_TEXT: &str = "txt text md markdown log csv tsv json jsonc xml yaml yml toml ini cfg conf tex rst srt vtt \
    rs py pyw ipynb js mjs cjs ts tsx jsx java kt kts c h cc cpp hpp cs go rb php swift dart scala lua r jl html htm css scss sass \
    less sql sh bash bat cmd ps1 vue svelte graphql proto gradle cmake";

const KIND_WORDS: &[(FileKind, &str)] = &[
    (FileKind::Pdf, "pdf pidief"),
    (FileKind::Image, "photo photos image images picture pictures pic pics tasveer png jpg jpeg"),
    (FileKind::Video, "video videos vidiyo movie movies film mp4"),
    (FileKind::Audio, "audio song songs music mp3 gaana gaane recording"),
    (FileKind::Document, "word doc docx document documents dokyument text txt"),
    (FileKind::Spreadsheet, "excel eksel sheet sheets spreadsheet xls xlsx csv"),
    (FileKind::Presentation, "powerpoint ppt pptx presentation presentations slides"),
    (FileKind::Archive, "zip rar archive"),
    (FileKind::Code, "code script"),
    (FileKind::Folder, "folder folders foldar directory"),
];

const FILLER_WORDS: &str = "file files fail failen the a an my mine of in on for ki ka ke ko mein me wala wali wale mera meri mere \
    please named called";

const SKIPPED_FOLDERS: &[&str] = &[
    "node_modules",
    "__pycache__",
    "venv",
    "site-packages",
    "appdata",
    "cache",
    "caches",
    "gpucache",
    "code cache",
    "steamapps",
    "xboxgames",
    "epic games",
    "system volume information",
];

const SKIPPED_AT_DRIVE_ROOT: &[&str] = &[
    "windows",
    "windows.old",
    "program files",
    "program files (x86)",
    "programdata",
    "perflogs",
    "recovery",
    "msocache",
    "windowsapps",
    "wpsystem",
];

static KIND_BY_EXTENSION: LazyLock<HashMap<&'static str, FileKind>> =
    LazyLock::new(|| KIND_EXTENSIONS.iter().flat_map(|(kind, list)| list.split_whitespace().map(|e| (e, *kind))).collect());
static OPENABLE_EXTENSIONS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| OPENABLE.split_whitespace().collect());
static TEXT_EXTENSIONS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| READABLE_TEXT.split_whitespace().collect());
static KIND_BY_WORD: LazyLock<HashMap<String, FileKind>> =
    LazyLock::new(|| KIND_WORDS.iter().flat_map(|(kind, list)| list.split_whitespace().map(|w| (fold(w), *kind))).collect());
static FILLERS: LazyLock<HashSet<String>> = LazyLock::new(|| FILLER_WORDS.split_whitespace().map(fold).collect());

#[derive(Debug, Serialize, Clone)]
pub struct FileHit {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub modified_ms: i64,
    pub size: u64,
    pub kind: Option<FileKind>,
    pub can_open: bool,
}

fn extension_of(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    (!stem.is_empty()).then(|| extension.to_ascii_lowercase())
}

fn kind_of(name: &str) -> Option<FileKind> {
    KIND_BY_EXTENSION.get(extension_of(name)?.as_str()).copied()
}

fn name_can_open(name: &str) -> bool {
    !name.contains(':') && extension_of(name).is_some_and(|e| OPENABLE_EXTENSIONS.contains(e.as_str()))
}

fn without_accent(c: char) -> char {
    match c {
        'à'..='å' | 'ā' => 'a',
        'À'..='Å' | 'Ā' => 'A',
        'è'..='ë' | 'ē' => 'e',
        'È'..='Ë' | 'Ē' => 'E',
        'ì'..='ï' | 'ī' => 'i',
        'Ì'..='Ï' | 'Ī' => 'I',
        'ò'..='ö' | 'ō' => 'o',
        'Ò'..='Ö' | 'Ō' => 'O',
        'ù'..='ü' | 'ū' => 'u',
        'Ù'..='Ü' | 'Ū' => 'U',
        'ñ' => 'n',
        'Ñ' => 'N',
        'ç' => 'c',
        'Ç' => 'C',
        _ => c,
    }
}

fn split_words(text: &str) -> Vec<String> {
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Digit,
        Upper,
        Lower,
        Break,
    }
    let class = |c: char| {
        if c.is_numeric() {
            Class::Digit
        } else if c.is_uppercase() {
            Class::Upper
        } else if c.is_alphanumeric() || is_devanagari(c) && !matches!(c, '।' | '॥') {
            Class::Lower
        } else {
            Class::Break
        }
    };
    let letters: Vec<(char, Class)> = text.chars().map(without_accent).map(|c| (c, class(c))).collect();
    let mut words = Vec::new();
    let mut word = String::new();
    for (i, &(c, kind)) in letters.iter().enumerate() {
        let before = if i == 0 { Class::Break } else { letters[i - 1].1 };
        let next_is_lower = letters.get(i + 1).is_some_and(|n| n.1 == Class::Lower);
        let starts_word = match (before, kind) {
            (_, Class::Break) => true,
            (Class::Digit, Class::Digit) => false,
            (Class::Digit, _) | (_, Class::Digit) | (Class::Lower, Class::Upper) => true,
            (Class::Upper, Class::Upper) => next_is_lower,
            _ => false,
        };
        if starts_word && !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        if kind != Class::Break {
            word.push(c);
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn sound(word: &str) -> String {
    const CLUSTERS: &[(&str, &str)] = &[
        ("tion", "sn"),
        ("sion", "sn"),
        ("ture", "cr"),
        ("scho", "sk"),
        ("sch", "s"),
        ("tch", "c"),
        ("ght", "t"),
        ("dge", "s"),
        ("dgi", "s"),
        ("ph", "f"),
        ("ch", "c"),
        ("ck", "k"),
        ("sh", "s"),
        ("gn", "n"),
    ];
    let latin: String = transliterate(word).to_lowercase().chars().map(without_accent).filter(|c| c.is_ascii_alphanumeric()).collect();
    let mut out = String::with_capacity(latin.len());
    let mut vowel_between = false;
    let mut push = |symbol: char, vowel_between: &mut bool| {
        if *vowel_between || !out.ends_with(symbol) {
            out.push(symbol);
        }
        *vowel_between = false;
    };
    let mut i = 0;
    while i < latin.len() {
        let rest = &latin[i..];
        if let Some((from, to)) = CLUSTERS.iter().find(|(from, _)| rest.starts_with(from)) {
            to.chars().for_each(|c| push(c, &mut vowel_between));
            i += from.len();
            continue;
        }
        let bytes = rest.as_bytes();
        let soft = matches!(bytes.get(1), Some(b'e' | b'i' | b'y'));
        match bytes[0] {
            b'a' | b'e' | b'i' | b'o' | b'u' if i == 0 => push('a', &mut vowel_between),
            b'a' | b'e' | b'i' | b'o' | b'u' => vowel_between = true,
            b'y' | b'h' if i > 0 => {}
            b'c' if soft => push('s', &mut vowel_between),
            b'c' | b'q' => push('k', &mut vowel_between),
            b'g' if soft => push('s', &mut vowel_between),
            b'j' | b'z' => push('s', &mut vowel_between),
            b'w' => push('v', &mut vowel_between),
            b'x' => {
                push('k', &mut vowel_between);
                push('s', &mut vowel_between);
            }
            b'n' if matches!(bytes.get(1), Some(b'p' | b'b')) => push('m', &mut vowel_between),
            other => push(char::from(other), &mut vowel_between),
        }
        i += 1;
    }
    out
}

struct Term {
    key: String,
    sound: String,
    length: usize,
    kind: Option<FileKind>,
    number: bool,
    spoken_in_hindi: bool,
    weight: f32,
}

impl Term {
    fn new(word: &str) -> Self {
        let key = fold(word);
        let spoken_in_hindi = word.chars().any(is_devanagari);
        let sound = sound(word);
        let kind = KIND_BY_WORD.get(&key).copied().or_else(|| {
            (spoken_in_hindi && sound.len() >= 3)
                .then(|| KIND_WORDS.iter().find(|(_, list)| list.split_whitespace().any(|w| self::sound(w) == sound)).map(|(k, _)| *k))
                .flatten()
        });
        Self {
            length: key.chars().count(),
            number: key.chars().all(|c| c.is_ascii_digit()),
            key,
            sound,
            kind,
            spoken_in_hindi,
            weight: 1.0,
        }
    }

    fn quality(&self, words: &[NameWord]) -> f32 {
        words.iter().map(|w| self.against(w)).fold(0.0, f32::max).max(self.against_joined(words))
    }

    fn against(&self, word: &NameWord) -> f32 {
        if self.key == word.key {
            return 1.0;
        }
        if self.number {
            return if self.length >= 4 && word.key.starts_with(&self.key) { 0.9 } else { 0.0 };
        }
        let ratio = self.length.min(word.length) as f32 / self.length.max(word.length).max(1) as f32;
        if self.length >= 3 && word.key.starts_with(&self.key) {
            return 0.75 + 0.2 * ratio;
        }
        if word.length >= 4 && ratio >= 0.7 && self.key.starts_with(&word.key) {
            return 0.8;
        }
        if self.length >= 5 && word.length >= 4 && within_distance(&self.key, &word.key, 1) {
            return 0.82;
        }
        if self.length >= 8 && word.length >= 7 && within_distance(&self.key, &word.key, 2) {
            return 0.72;
        }
        if self.sound.len() >= 3 && self.length >= 4 {
            let spoken = word.sound();
            let (same, longer) = if self.spoken_in_hindi { (0.86, 0.78) } else { (0.6, 0.0) };
            if self.sound == spoken {
                return same;
            }
            if self.sound.len() >= 4 && spoken.starts_with(&self.sound) {
                return longer;
            }
        }
        if self.length >= 4 && word.key.contains(&self.key) { 0.6 } else { 0.0 }
    }

    fn against_joined(&self, words: &[NameWord]) -> f32 {
        let joined = |pair: &[NameWord]| {
            self.key.len() == pair[0].key.len() + pair[1].key.len()
                && self.key.starts_with(&pair[0].key)
                && self.key.ends_with(&pair[1].key)
        };
        if words.windows(2).any(joined) { 0.95 } else { 0.0 }
    }
}

struct NameWord {
    original: String,
    key: String,
    length: usize,
    sound: std::cell::OnceCell<String>,
}

impl NameWord {
    fn sound(&self) -> &str {
        self.sound.get_or_init(|| sound(&self.original))
    }
}

fn name_words(text: &str) -> Vec<NameWord> {
    split_words(text)
        .into_iter()
        .filter_map(|original| {
            let key = fold(&original);
            (!key.is_empty()).then(|| NameWord { length: key.chars().count(), key, original, sound: Default::default() })
        })
        .collect()
}

struct Matcher {
    terms: Vec<Term>,
    kind: Option<FileKind>,
    newest: bool,
    now_ms: i64,
}

impl Matcher {
    fn new(query: &FileQuery) -> Self {
        let mut terms: Vec<Term> = split_words(&query.words).iter().map(|w| Term::new(w)).filter(|t| !t.key.is_empty()).collect();
        if terms.iter().any(|t| !FILLERS.contains(&t.key)) {
            terms.retain(|t| !FILLERS.contains(&t.key));
        } else {
            terms.clear();
        }
        if terms.iter().any(|t| t.kind.is_none()) {
            terms.iter_mut().filter(|t| t.kind.is_some()).for_each(|t| t.weight = 0.5);
        }
        Self { terms, kind: query.kind, newest: query.newest, now_ms: to_ms(SystemTime::now()) }
    }

    fn by_date_only(&self) -> bool {
        self.terms.is_empty()
    }

    fn accepts_kind(&self, kind: Option<FileKind>) -> bool {
        match self.kind {
            None => !self.by_date_only() || kind.is_some_and(|k| k != FileKind::Folder),
            Some(FileKind::Document) if !self.newest && !self.by_date_only() => {
                matches!(kind, Some(FileKind::Document | FileKind::Pdf))
            }
            wanted => kind == wanted,
        }
    }

    fn share(&self, words: &[NameWord], kind: Option<FileKind>, folder: &[NameWord]) -> Option<f32> {
        let mut qualities: Vec<f32> = self.terms.iter().map(|t| t.quality(words)).collect();
        for i in 1..self.terms.len() {
            let joined = [self.terms[i - 1].key.as_str(), self.terms[i].key.as_str()].concat();
            if words.iter().any(|w| w.key == joined) {
                qualities[i - 1] = qualities[i - 1].max(0.95);
                qualities[i] = qualities[i].max(0.95);
            }
        }
        let only_kinds = self.terms.iter().all(|t| t.kind.is_some());
        if !only_kinds && !self.terms.iter().zip(&qualities).any(|(t, q)| t.kind.is_none() && *q > 0.0) {
            return None;
        }
        for (term, quality) in self.terms.iter().zip(&mut qualities) {
            if term.kind.is_some() && term.kind == kind {
                *quality = quality.max(0.9);
            }
            if *quality == 0.0 && folder.iter().any(|w| term.against(w) >= 0.75) {
                *quality = 0.6;
            }
        }
        let weight: f32 = self.terms.iter().map(|t| t.weight).sum();
        let share = self.terms.iter().zip(&qualities).map(|(t, q)| t.weight * q).sum::<f32>() / weight;
        (share >= WEAKEST_MATCH).then_some(share)
    }

    fn judge(&self, name: &str, kind: Option<FileKind>, folder: &[NameWord], modified_ms: i64) -> Option<(f32, i64)> {
        if !self.accepts_kind(kind) {
            return None;
        }
        if self.by_date_only() {
            return Some((1.0, 0));
        }
        let stem = match kind {
            Some(FileKind::Folder) => name,
            _ => name.rsplit_once('.').map_or(name, |(stem, _)| if stem.is_empty() { name } else { stem }),
        };
        let words = name_words(stem);
        let share = self.share(&words, kind, folder)?;
        if self.newest {
            return Some((share, i64::from(share >= STRONG_MATCH)));
        }
        let covered = (self.terms.len() as f32 / words.len().max(1) as f32).min(1.0);
        let usefulness = match kind {
            Some(FileKind::Pdf) if self.kind == Some(FileKind::Document) => -6.0,
            Some(FileKind::Pdf | FileKind::Document | FileKind::Spreadsheet | FileKind::Presentation) => 3.0,
            Some(FileKind::Image | FileKind::Video | FileKind::Audio | FileKind::Folder) => 2.0,
            Some(FileKind::Archive) => 1.0,
            Some(FileKind::Code) => 0.0,
            None => -6.0,
        };
        let age_days = (self.now_ms - modified_ms).max(0) as f32 / 86_400_000.0;
        let score = share * 100.0 + covered * 8.0 + usefulness + 3.0 / (1.0 + age_days / 30.0);
        Some((share, (score * 100.0) as i64))
    }
}

struct Candidate {
    path: PathBuf,
    kind: Option<FileKind>,
    modified_ms: i64,
    size: u64,
    share: f32,
    rank: i64,
}

struct Best {
    keep: usize,
    items: Vec<Candidate>,
    strongest: f32,
}

impl Best {
    fn new(keep: usize) -> Self {
        Self { keep, items: Vec::new(), strongest: 0.0 }
    }

    fn add(&mut self, candidate: Candidate) {
        self.strongest = self.strongest.max(candidate.share);
        self.items.push(candidate);
        if self.items.len() >= self.keep * 4 {
            self.shrink();
        }
    }

    fn shrink(&mut self) {
        self.items.sort_by_key(|c| std::cmp::Reverse((c.rank, c.modified_ms)));
        self.items.truncate(self.keep);
    }

    fn finish(mut self, limit: usize) -> Vec<FileHit> {
        self.shrink();
        let weakest = self.strongest * 0.6;
        self.items.into_iter().filter(|c| c.share >= weakest).take(limit).map(FileHit::from).collect()
    }
}

impl From<Candidate> for FileHit {
    fn from(candidate: Candidate) -> Self {
        let name = candidate.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let is_folder = candidate.kind == Some(FileKind::Folder);
        Self {
            can_open: checked_path(&candidate.path).is_ok() && (is_folder || name_can_open(&name)),
            path: candidate.path.to_string_lossy().into_owned(),
            folder: candidate.path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            name,
            modified_ms: candidate.modified_ms,
            size: candidate.size,
            kind: candidate.kind,
        }
    }
}

struct Outcome {
    hits: Vec<FileHit>,
    complete: bool,
    entries: usize,
    folders: usize,
}

struct Places {
    near: Vec<PathBuf>,
    far: Vec<PathBuf>,
}

impl Places {
    fn on_this_pc(matcher: &Matcher) -> Self {
        let folders = |ids: &[&GUID]| ids.iter().filter_map(|id| known_folder(id).ok()).filter(|p| p.is_dir()).collect::<Vec<_>>();
        if matcher.by_date_only() {
            let mut near = folders(&[&FOLDERID_Downloads, &FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Pictures]);
            match matcher.kind {
                Some(FileKind::Video) => near.extend(folders(&[&FOLDERID_Videos])),
                Some(FileKind::Audio) => near.extend(folders(&[&FOLDERID_Music])),
                _ => {}
            }
            return Self { near, far: Vec::new() };
        }
        let mut near =
            folders(&[&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music]);
        for variable in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
            near.extend(std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute() && p.is_dir()));
        }
        let mut far = folders(&[&FOLDERID_Profile]);
        let system = far.first().and_then(|home| home.ancestors().last()).map(Path::to_path_buf);
        far.extend(fixed_drives().into_iter().filter(|d| Some(d) != system.as_ref()));
        far.extend(system);
        Self { near, far }
    }
}

fn fixed_drives() -> Vec<PathBuf> {
    let present = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| present & (1 << i) != 0)
        .map(|i| format!("{}:\\", char::from(b'A' + i)))
        .filter(|root| unsafe { GetDriveTypeW(&HSTRING::from(root.as_str())) } == DRIVE_FIXED)
        .map(PathBuf::from)
        .collect()
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

fn to_ms(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

struct Walk<'a> {
    matcher: &'a Matcher,
    cancelled: &'a dyn Fn() -> bool,
    deadline: Instant,
    visited: HashSet<String>,
    best: Best,
    entries: usize,
    folders: usize,
    interrupted: bool,
}

impl Walk<'_> {
    fn stopped(&mut self) -> bool {
        self.interrupted = self.interrupted || (self.cancelled)() || Instant::now() >= self.deadline;
        self.interrupted
    }

    fn run(&mut self, roots: &[PathBuf]) {
        let fresh: Vec<&PathBuf> = roots.iter().filter(|r| self.visited.insert(path_key(r))).collect();
        for root in fresh {
            let mut waiting = VecDeque::from([root.clone()]);
            while let Some(folder) = if waiting.len() > MAX_WAITING_FOLDERS { waiting.pop_back() } else { waiting.pop_front() } {
                if self.stopped() {
                    return;
                }
                self.scan(&folder, &mut waiting);
            }
        }
    }

    fn scan(&mut self, folder: &Path, waiting: &mut VecDeque<PathBuf>) {
        let Ok(entries) = fs::read_dir(folder) else { return };
        self.folders += 1;
        let at_root = folder.parent().is_none();
        let folder_words = folder.file_name().map(|n| name_words(&n.to_string_lossy())).unwrap_or_default();
        for entry in entries.flatten() {
            self.entries += 1;
            if self.entries.is_multiple_of(512) && self.stopped() {
                return;
            }
            self.consider(&entry, folder, at_root, &folder_words, waiting);
        }
    }

    fn consider(&mut self, entry: &DirEntry, folder: &Path, at_root: bool, words: &[NameWord], waiting: &mut VecDeque<PathBuf>) {
        let (Ok(file_type), Ok(details)) = (entry.file_type(), entry.metadata()) else { return };
        if file_type.is_symlink() || details.file_attributes() & (HIDDEN | SYSTEM) != 0 {
            return;
        }
        let raw_name = entry.file_name();
        let name = raw_name.to_string_lossy();
        let is_folder = file_type.is_dir();
        if is_folder {
            if skipped_folder(&name, folder, at_root) {
                return;
            }
            let path = entry.path();
            if guard::current().path(&path) {
                return;
            }
            if !self.visited.contains(&path_key(&path)) {
                waiting.push_back(path);
            }
        }
        let kind = if is_folder { Some(FileKind::Folder) } else { kind_of(&name) };
        let modified_ms = details.modified().map_or(0, to_ms);
        if let Some((share, rank)) = self.matcher.judge(&name, kind, words, modified_ms) {
            let size = if is_folder { 0 } else { details.len() };
            self.best.add(Candidate { path: entry.path(), kind, modified_ms, size, share, rank });
        }
    }
}

fn skipped_folder(name: &str, parent: &Path, at_drive_root: bool) -> bool {
    let listed = |names: &[&str]| names.iter().any(|n| n.eq_ignore_ascii_case(name));
    name.starts_with(['.', '$'])
        || listed(SKIPPED_FOLDERS)
        || at_drive_root && listed(SKIPPED_AT_DRIVE_ROOT)
        || name.eq_ignore_ascii_case("target") && ["Cargo.toml", "pom.xml"].iter().any(|f| parent.join(f).exists())
}

fn search(query: &FileQuery, limit: usize, cancelled: &dyn Fn() -> bool, budget: Duration) -> Outcome {
    let matcher = Matcher::new(query);
    search_places(&matcher, &Places::on_this_pc(&matcher), limit, cancelled, budget)
}

fn search_places(matcher: &Matcher, places: &Places, limit: usize, cancelled: &dyn Fn() -> bool, budget: Duration) -> Outcome {
    if limit == 0 || matcher.by_date_only() && !matcher.newest && matcher.kind.is_none() {
        return Outcome { hits: Vec::new(), complete: true, entries: 0, folders: 0 };
    }
    let mut walk = Walk {
        matcher,
        cancelled,
        deadline: Instant::now() + budget,
        visited: HashSet::new(),
        best: Best::new(limit.clamp(24, 500)),
        entries: 0,
        folders: 0,
        interrupted: false,
    };
    walk.run(&places.near);
    if walk.best.strongest < STRONG_MATCH {
        walk.run(&places.far);
    }
    let (entries, folders, complete) = (walk.entries, walk.folders, !walk.interrupted);
    let hits = if cancelled() { Vec::new() } else { walk.best.finish(limit) };
    Outcome { hits, complete, entries, folders }
}

pub fn find(query: &FileQuery, limit: usize, cancelled: &dyn Fn() -> bool) -> Vec<FileHit> {
    find_with_coverage(query, limit, cancelled).0
}

pub fn find_with_coverage(query: &FileQuery, limit: usize, cancelled: &dyn Fn() -> bool) -> (Vec<FileHit>, bool) {
    let started = Instant::now();
    let outcome = search(query, limit, cancelled, SEARCH_BUDGET);
    let Outcome { hits, complete, entries, folders } = &outcome;
    tracing::debug!(entries, folders, complete, hits = hits.len(), elapsed = ?started.elapsed(), "file search finished");
    let fence = guard::current();
    let hits = outcome.hits.into_iter().filter(|h| !fence.path(Path::new(&h.path))).collect();
    (hits, outcome.complete)
}

fn checked_path(path: &Path) -> Result<()> {
    let on_a_drive = matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    let climbs = path.components().any(|c| c == Component::ParentDir);
    if !on_a_drive || !path.is_absolute() || climbs {
        bail!("only files on this PC can be used");
    }
    if path.components().any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().contains([':', '{']))) {
        bail!("that is not a normal file name");
    }
    if guard::current().path(path) {
        bail!("that folder is on your list of folders I may not open");
    }
    Ok(())
}

pub fn describe(path: &Path) -> Result<FileHit> {
    checked_path(path)?;
    let details = fs::metadata(path).context("that file does not exist any more")?;
    let kind = if details.is_dir() { Some(FileKind::Folder) } else { path.file_name().and_then(|name| kind_of(&name.to_string_lossy())) };
    Ok(FileHit::from(Candidate {
        path: path.to_path_buf(),
        kind,
        modified_ms: details.modified().map_or(0, to_ms),
        size: if details.is_dir() { 0 } else { details.len() },
        share: 1.0,
        rank: 0,
    }))
}

fn openable(path: &Path) -> Result<String> {
    checked_path(path)?;
    let name = path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let details = fs::metadata(path).with_context(|| format!("{name} does not exist any more"))?;
    if !details.is_dir() && !name_can_open(&name) {
        bail!("{name} is not a document, picture, video, song or archive, so I will not open it by voice; I can show it in its folder");
    }
    Ok(name)
}

pub fn open(path: &Path) -> Result<()> {
    let name = openable(path)?;
    let _com = ComScope::enter()?;
    let item = ItemIdList::parse(&HSTRING::from(path)).map_err(|e| explain_open(&name, e))?;
    shell_open(ShellTarget::Item(&item)).map_err(|e| explain_open(&name, e))
}

pub fn reveal(path: &Path) -> Result<()> {
    checked_path(path)?;
    if !path.exists() {
        bail!("that file does not exist any more");
    }
    let _com = ComScope::enter()?;
    let item = ItemIdList::parse(&HSTRING::from(path)).context("Explorer could not find that file")?;
    unsafe { SHOpenFolderAndSelectItems(item.as_ptr(), None, 0) }.context("Explorer could not show that file")
}

#[derive(Default)]
struct LimitedText {
    text: String,
    chars: usize,
    full: bool,
}

impl LimitedText {
    fn push(&mut self, piece: &str) {
        for c in piece.chars() {
            if self.chars == MAX_TEXT_CHARS {
                self.full = true;
                return;
            }
            self.text.push(c);
            self.chars += 1;
        }
    }

    fn finish(self) -> String {
        let mut out = String::with_capacity(self.text.len());
        let mut blank_lines = 0;
        for line in self.text.lines().map(str::trim_end) {
            blank_lines = if line.is_empty() { blank_lines + 1 } else { 0 };
            if blank_lines < 2 && !(out.is_empty() && line.is_empty()) {
                out.push_str(line);
                out.push('\n');
            }
        }
        out.truncate(out.trim_end().len());
        if self.full {
            out.push_str(CUT_NOTE);
        }
        out
    }
}

pub fn read_text(path: &Path) -> Result<String> {
    checked_path(path)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let details = fs::metadata(path).with_context(|| format!("{name} does not exist any more"))?;
    if details.is_dir() {
        bail!("{name} is a folder, not a file");
    }
    let extension = extension_of(&name).unwrap_or_default();
    let is_text = TEXT_EXTENSIONS.contains(extension.as_str());
    if !is_text && !matches!(extension.as_str(), "docx" | "pdf") {
        bail!("I can read text, code, Word (.docx) and PDF files, but not {name}");
    }
    if details.len() > MAX_INPUT_BYTES {
        bail!("{name} is larger than 20 MB, which is too big for me to read");
    }
    let file = File::open(path).with_context(|| format!("{name} could not be opened; another program may be using it"))?;
    let text = match extension.as_str() {
        "docx" => read_docx(file),
        "pdf" => read_pdf(file),
        _ => read_plain(file),
    }
    .with_context(|| format!("{name} could not be read"))?;
    if text.trim().is_empty() {
        bail!("{name} has no text in it");
    }
    Ok(text)
}

fn read_plain(file: File) -> Result<String> {
    let limit = MAX_TEXT_CHARS * 4 + 4;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    let cut = bytes.len() > limit;
    bytes.truncate(limit);
    let mut text = LimitedText::default();
    text.push(&decode(&bytes, cut)?);
    text.full |= cut;
    Ok(text.finish())
}

fn decode(bytes: &[u8], cut: bool) -> Result<String> {
    let wide = |body: &[u8], read: fn([u8; 2]) -> u16| {
        String::from_utf16_lossy(&body.as_chunks::<2>().0.iter().map(|p| read(*p)).collect::<Vec<_>>())
    };
    if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return Ok(wide(body, u16::from_le_bytes));
    }
    if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return Ok(wide(body, u16::from_be_bytes));
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if body.contains(&0) {
        bail!("it does not contain readable text");
    }
    match std::str::from_utf8(body) {
        Ok(text) => Ok(text.to_owned()),
        Err(error) if cut && error.error_len().is_none() => Ok(String::from_utf8_lossy(&body[..error.valid_up_to()]).into_owned()),
        Err(_) => decode_system_codepage(body),
    }
}

fn decode_system_codepage(bytes: &[u8]) -> Result<String> {
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let length = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    let mut wide = vec![0u16; usize::try_from(length)?];
    let written = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut wide)) };
    if written <= 0 {
        bail!("its text encoding is not supported");
    }
    Ok(String::from_utf16_lossy(&wide[..written as usize]))
}

fn read_docx(mut file: File) -> Result<String> {
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).context("it is empty or damaged")?;
    if magic == [0xD0, 0xCF, 0x11, 0xE0] {
        bail!("it is protected with a password or saved in the old Word format");
    }
    file.seek(SeekFrom::Start(0))?;
    let mut archive = zip::ZipArchive::new(BufReader::new(file)).context("it is not a valid Word file")?;
    let body = archive.by_name("word/document.xml").context("it is not a valid Word file")?;
    read_word_xml(BufReader::new(body.take(MAX_DOCX_XML_BYTES)))
}

fn read_word_xml(source: impl io::BufRead) -> Result<String> {
    let mut reader = quick_xml::Reader::from_reader(source);
    let mut buffer = Vec::new();
    let mut text = LimitedText::default();
    let (mut in_text, mut fallback) = (false, 0usize);
    while !text.full {
        buffer.clear();
        let event = match reader.read_event_into(&mut buffer) {
            Ok(event) => event,
            Err(_) if text.chars > 0 => {
                text.full = true;
                break;
            }
            Err(error) => return Err(error).context("the Word file is damaged"),
        };
        match event {
            Event::Start(tag) => match tag.local_name().as_ref() {
                "Fallback" => fallback += 1,
                "t" if fallback == 0 => in_text = true,
                _ => {}
            },
            Event::End(tag) => match tag.local_name().as_ref() {
                "Fallback" => fallback = fallback.saturating_sub(1),
                "t" => in_text = false,
                "p" if fallback == 0 => text.push("\n"),
                "tc" if fallback == 0 => text.push("\t"),
                _ => {}
            },
            Event::Empty(tag) if fallback == 0 => match tag.local_name().as_ref() {
                "tab" => text.push("\t"),
                "br" | "cr" => text.push("\n"),
                _ => {}
            },
            Event::Text(piece) if in_text => text.push(&piece),
            Event::GeneralRef(reference) if in_text => {
                if let Some(c) = reference.resolve_char_ref()? {
                    text.push(c.encode_utf8(&mut [0; 4]));
                } else if let Some(known) = quick_xml::escape::resolve_predefined_entity(&reference) {
                    text.push(known);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(text.finish())
}

fn read_pdf(mut file: File) -> Result<String> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let (sender, receiver) = mpsc::sync_channel(1);
    let abandoned = Arc::new(AtomicBool::new(false));
    let stop = abandoned.clone();
    std::thread::Builder::new()
        .name("pdf-reader".into())
        .stack_size(PDF_STACK_BYTES)
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| extract_pdf(&bytes, &stop)));
            let _ = sender.send(result.unwrap_or_else(|_| Err(anyhow!("the PDF is damaged"))));
        })
        .context("there is not enough memory to read the PDF")?;
    receiver.recv_timeout(PDF_TIME).unwrap_or_else(|_| {
        abandoned.store(true, Ordering::Relaxed);
        Err(anyhow!("the PDF is too complicated to read"))
    })
}

struct PdfSink<'a> {
    text: LimitedText,
    stop: &'a AtomicBool,
}

impl io::Write for PdfSink<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.text.push(&String::from_utf8_lossy(bytes));
        if self.text.full || self.stop.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::QuotaExceeded.into());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn extract_pdf(bytes: &[u8], stop: &AtomicBool) -> Result<String> {
    check_pdf_size(bytes)?;
    let mut document = pdf_extract::Document::load_mem(bytes).map_err(|e| match e {
        pdf_extract::Error::Decryption(_) | pdf_extract::Error::InvalidPassword => anyhow!("the PDF is protected with a password"),
        other => anyhow!("the PDF is damaged: {other}"),
    })?;
    if document.is_encrypted() && document.decrypt("").is_err() {
        bail!("the PDF is protected with a password");
    }
    let pages: Vec<u32> = document.get_pages().into_keys().collect();
    if pages.is_empty() {
        bail!("the PDF has no pages");
    }
    let mut sink = PdfSink { text: LimitedText::default(), stop };
    let mut failed = 0;
    for page in &pages {
        let result = catch_unwind(AssertUnwindSafe(|| {
            let writer: &mut dyn io::Write = &mut sink;
            pdf_extract::output_doc_page(&document, &mut pdf_extract::PlainTextOutput::new(writer), *page).is_ok()
        }));
        if sink.text.full || stop.load(Ordering::Relaxed) {
            break;
        }
        failed += usize::from(!result.unwrap_or(false));
        sink.text.push("\n\n");
    }
    let letters = sink.text.text.chars().filter(|c| c.is_alphanumeric()).take(FEWEST_PDF_LETTERS).count();
    if letters < FEWEST_PDF_LETTERS {
        if failed == pages.len() {
            bail!("the text of the PDF could not be decoded");
        }
        bail!("the PDF has no text layer; it looks like a scan or a picture");
    }
    let mut text = sink.text.finish();
    if failed > 0 {
        text.push_str(&format!("\n\n[{failed} of {} pages could not be read.]", pages.len()));
    }
    Ok(text)
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn check_pdf_size(bytes: &[u8]) -> Result<()> {
    const TOO_BIG: &str = "the PDF unpacks to far more data than I can safely read";
    let mut total = 0u64;
    let mut objects = 0u64;
    let mut position = 0;
    while let Some(found) = find_bytes(&bytes[position..], b"stream") {
        let keyword = position + found;
        position = keyword + b"stream".len();
        if bytes[..keyword].ends_with(b"end") {
            continue;
        }
        let header_start = keyword.saturating_sub(1024);
        let window = &bytes[header_start..keyword];
        let header = window.windows(4).rposition(|w| w == b" obj").map_or(window, |p| &window[p..]);
        let mut start = position;
        while matches!(bytes.get(start), Some(b'\r' | b'\n' | b' ')) {
            start += 1;
        }
        let body = &bytes[start..];
        if find_bytes(header, b"LZW").is_some() {
            let length = find_bytes(&body[..body.len().min(MAX_PDF_LZW_BYTES + 32)], b"endstream");
            if length.is_none() && find_bytes(header, b"/Image").is_none() {
                bail!(TOO_BIG);
            }
            continue;
        }
        if find_bytes(header, b"/Image").is_some() && find_bytes(header, b"/Width").is_some() {
            continue;
        }
        let size = unpacked_size(body, 0);
        total += size;
        if find_bytes(header, b"/ObjStm").is_some() {
            objects += size;
        }
        if size > MAX_PDF_STREAM_BYTES || total > MAX_PDF_TOTAL_BYTES || objects > MAX_PDF_OBJECT_BYTES {
            bail!(TOO_BIG);
        }
    }
    Ok(())
}

fn unpacked_size(source: impl Read, depth: usize) -> u64 {
    let mut decoder = ZlibDecoder::new(source);
    let mut chunk = [0u8; 16 << 10];
    let mut size = 0u64;
    let mut head = Vec::new();
    loop {
        match decoder.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(count) => {
                size += count as u64;
                if head.len() < 2 {
                    head.extend_from_slice(&chunk[..count.min(2)]);
                }
                if size > MAX_PDF_TOTAL_BYTES {
                    break;
                }
            }
        }
    }
    let nested = depth == 0 && matches!(head.as_slice(), [0x78, second, ..] if (0x7800 + u16::from(*second)) % 31 == 0);
    if nested { size.max(MAX_PDF_STREAM_BYTES + 1) } else { size }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn query(words: &str, kind: Option<FileKind>, newest: bool) -> FileQuery {
        FileQuery { words: words.into(), kind, newest }
    }

    fn tree(files: &[&str]) -> TempDir {
        let root = tempfile::Builder::new().prefix("jarvis").tempdir().unwrap();
        for (age, file) in files.iter().enumerate() {
            let path = root.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let handle = File::create(&path).unwrap();
            handle.set_modified(SystemTime::now() - Duration::from_secs(3600 * (age as u64 + 1))).unwrap();
        }
        root
    }

    fn names(root: &TempDir, q: FileQuery) -> Vec<String> {
        let places = Places { near: vec![root.path().to_path_buf()], far: Vec::new() };
        let hits = search_places(&Matcher::new(&q), &places, 10, &|| false, Duration::from_secs(5)).hits;
        hits.into_iter().map(|h| h.name).collect()
    }

    #[test]
    fn names_are_split_into_words() {
        assert_eq!(split_words("Budget-FY26"), ["Budget", "FY", "26"]);
        assert_eq!(split_words("myHTMLParser_v2 final"), ["my", "HTML", "Parser", "v", "2", "final"]);
        assert_eq!(split_words("मेरा रिज्यूम"), ["मेरा", "रिज्यूम"]);
        assert_eq!(split_words("Résumé"), ["Resume"]);
    }

    #[test]
    fn hindi_spelling_sounds_like_english() {
        for (hindi, english) in [
            ("रिज्यूम", "resume"),
            ("बजट", "budget"),
            ("प्रेजेंटेशन", "presentation"),
            ("इनवॉइस", "invoice"),
            ("सर्टिफिकेट", "certificate"),
            ("असाइनमेंट", "assignment"),
            ("प्रोजेक्ट", "project"),
            ("आधार", "aadhaar"),
            ("पासपोर्ट", "passport"),
            ("मार्कशीट", "marksheet"),
            ("एक्सेल", "excel"),
            ("कॉलेज", "college"),
        ] {
            assert_eq!(sound(hindi), sound(english), "{hindi} {english}");
        }
    }

    #[test]
    fn spoken_names_find_files() {
        let root = tree(&[
            "Resume_2026.pdf",
            "old/Resume_2024.pdf",
            "Budget-FY26.xlsx",
            "Budget notes.txt",
            "photos/IMG_20260102.jpg",
            "College/assignment1.docx",
            "BioData.docx",
            "summary.txt",
        ]);
        assert_eq!(names(&root, query("रिज्यूम", None, false)), ["Resume_2026.pdf", "Resume_2024.pdf"]);
        assert_eq!(names(&root, query("resume 2024", None, false))[0], "Resume_2024.pdf");
        assert_eq!(names(&root, query("budget excel", None, false))[0], "Budget-FY26.xlsx");
        assert_eq!(names(&root, query("बजट", Some(FileKind::Spreadsheet), false)), ["Budget-FY26.xlsx"]);
        assert_eq!(names(&root, query("college assignment", None, false))[0], "assignment1.docx");
        assert_eq!(names(&root, query("bio data", None, false)), ["BioData.docx"]);
        assert_eq!(names(&root, query("biodata file", None, false)), ["BioData.docx"]);
        assert_eq!(names(&root, query("resum", None, false))[0], "Resume_2026.pdf");
        assert_eq!(names(&root, query("college", Some(FileKind::Folder), false)), ["College"]);
        assert!(names(&root, query("passport", None, false)).is_empty());
        assert!(names(&root, query("", None, false)).is_empty());
    }

    #[test]
    fn newest_sorts_by_time_and_kind() {
        let root = tree(&["a.crdownload", "b.jpg", "c.pdf", "deep/er/d.pdf", "Invoice 1.pdf", "Invoice 2.pdf"]);
        assert_eq!(names(&root, query("", Some(FileKind::Pdf), true))[..2], ["c.pdf", "d.pdf"]);
        assert_eq!(names(&root, query("", None, true))[0], "b.jpg");
        assert_eq!(names(&root, query("invoice", None, true)), ["Invoice 1.pdf", "Invoice 2.pdf"]);
    }

    #[test]
    fn noise_folders_and_links_are_skipped() {
        let root =
            tree(&["node_modules/thesis.pdf", ".git/thesis.pdf", "app/Cargo.toml", "app/target/thesis.pdf", "sales/target/thesis.pdf"]);
        let outside = tree(&["thesis.pdf"]);
        let link = root.path().join("link");
        let made = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(&link).arg(outside.path()).output().unwrap();
        assert!(made.status.success());
        assert_eq!(names(&root, query("thesis", None, false)).len(), 1);
        fs::remove_dir(link).unwrap();
        assert!(outside.path().join("thesis.pdf").exists());
    }

    #[test]
    fn far_places_are_used_only_without_a_strong_match() {
        let (near, far) = (tree(&["report.pdf"]), tree(&["report.pdf", "passport.pdf"]));
        let places = Places { near: vec![near.path().into()], far: vec![near.path().into(), far.path().into()] };
        let run = |words: &str| {
            search_places(&Matcher::new(&query(words, None, false)), &places, 10, &|| false, Duration::from_secs(5)).hits.len()
        };
        assert_eq!(run("report"), 1);
        assert_eq!(run("passport"), 1);
        let stopped = search_places(&Matcher::new(&query("report", None, false)), &places, 10, &|| true, Duration::from_secs(5));
        assert!(stopped.hits.is_empty() && !stopped.complete);
    }

    #[test]
    fn results_stay_bounded() {
        let mut best = Best::new(24);
        for i in 0..10_000 {
            best.add(Candidate { path: format!("C:\\{i}").into(), kind: None, modified_ms: i, size: 0, share: 1.0, rank: i });
            assert!(best.items.len() < 96);
        }
        let hits = best.finish(5);
        assert_eq!(hits.len(), 5);
        assert_eq!(hits[0].name, "9999");
    }

    #[test]
    fn programs_and_scripts_never_open() {
        let blocked = "exe msi bat cmd ps1 vbs vbe js jse wsf wsh hta scr com pif reg lnk url jar msc cpl appref-ms py pyw sh dll chm \
            inf iso docm xlsm pptm jsx rb php gadget application settingcontent-ms scf";
        let root = tempfile::tempdir().unwrap();
        for extension in blocked.split_whitespace() {
            let path = root.path().join(format!("resume.pdf.{extension}"));
            File::create(&path).unwrap();
            assert!(openable(&path).is_err(), "{extension}");
            assert!(openable(&root.path().join(format!("resume.pdf.{}", extension.to_uppercase()))).is_err());
        }
        for name in ["resume.pdf", "a.DOCX", "song.mp3", "main.rs"] {
            let path = root.path().join(name);
            File::create(&path).unwrap();
            assert!(openable(&path).is_ok(), "{name}");
        }
        assert!(openable(root.path()).is_ok());
        for path in ["resume.pdf", "\\\\server\\share\\a.pdf", "C:\\x\\..\\a.pdf", "C:\\a.exe:b.pdf", "https://x/a.pdf", ""] {
            assert!(openable(Path::new(path)).is_err(), "{path}");
        }
        assert!(openable(&root.path().join("missing.pdf")).is_err());
    }

    fn written(name: &str, bytes: &[u8]) -> (TempDir, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(name);
        fs::write(&path, bytes).unwrap();
        (root, path)
    }

    fn docx(xml: &[u8]) -> Vec<u8> {
        let mut archive = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        archive.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
        archive.write_all(xml).unwrap();
        archive.finish().unwrap().into_inner()
    }

    #[test]
    fn one_path_can_be_described() {
        let (root, path) = written("Screenshot_1.png", b"12345");
        let hit = describe(&path).unwrap();
        assert_eq!((hit.name.as_str(), hit.size, hit.kind, hit.can_open), ("Screenshot_1.png", 5, Some(FileKind::Image), true));
        assert_eq!(hit.folder, root.path().to_string_lossy());
        assert!(hit.modified_ms > 0);
        assert_eq!(describe(root.path()).unwrap().kind, Some(FileKind::Folder));
        assert!(describe(&root.path().join("none.png")).is_err());
    }

    #[test]
    fn plain_text_in_any_encoding() {
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("नमस्ते".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for (bytes, expected) in
            [("नमस्ते Sir".as_bytes().to_vec(), "नमस्ते Sir"), (b"\xEF\xBB\xBFhello\r\nworld".to_vec(), "hello\nworld"), (utf16, "नमस्ते")]
        {
            let (_root, path) = written("a.txt", &bytes);
            assert_eq!(read_text(&path).unwrap(), expected);
        }
        let (_root, path) = written("a.txt", b"caf\xE9");
        assert!(read_text(&path).unwrap().starts_with("caf"));
        let (_root, path) = written("a.txt", b"\0\0\x01binary");
        assert!(read_text(&path).is_err());
        let (_root, path) = written("a.exe", b"MZ");
        assert!(read_text(&path).is_err());
        let (_root, path) = written("empty.txt", b"  ");
        assert!(read_text(&path).is_err());
        let (_root, path) = written("long.txt", "क".repeat(200_000).as_bytes());
        let text = read_text(&path).unwrap();
        assert!(text.ends_with(CUT_NOTE));
        assert_eq!(text.chars().filter(|c| *c == 'क').count(), MAX_TEXT_CHARS);
    }

    #[test]
    fn word_files() {
        let xml = r#"<?xml version="1.0"?><w:document xmlns:w="w" xmlns:mc="mc"><w:body>
            <w:p><w:r><w:t>Tom &amp; Jerry &#x41;</w:t></w:r><w:r><w:tab/><w:t xml:space="preserve"> end</w:t></w:r></w:p>
            <w:p><w:r><w:delText>gone</w:delText><mc:Fallback><w:t>twice</w:t></mc:Fallback><w:t>नमस्ते</w:t></w:r></w:p>
            </w:body></w:document>"#;
        let (_root, path) = written("a.docx", &docx(xml.as_bytes()));
        assert_eq!(read_text(&path).unwrap(), "Tom & Jerry A\t end\nनमस्ते");
        let (_root, path) = written("locked.docx", &[0xD0, 0xCF, 0x11, 0xE0, 0, 0, 0, 0]);
        assert!(format!("{:#}", read_text(&path).unwrap_err()).contains("password"));
        let (_root, path) = written("bad.docx", b"PK\x03\x04garbage");
        assert!(read_text(&path).is_err());
    }

    #[test]
    fn word_bombs_are_cut_off() {
        let mut xml = b"<w:document><w:p><w:t>".to_vec();
        xml.resize(120 << 20, b'a');
        let packed = docx(&xml);
        drop(xml);
        assert!(packed.len() < 1 << 20);
        let (_root, path) = written("bomb.docx", &packed);
        if let Ok(text) = read_text(&path) {
            assert!(text.chars().count() <= MAX_TEXT_CHARS + CUT_NOTE.len());
        }
    }

    fn pdf(content: &[u8], filter: &str) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";
        let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>";
        let mut stream = format!("<< /Length {} {filter} >>\nstream\n", content.len()).into_bytes();
        stream.extend_from_slice(content);
        stream.extend_from_slice(b"\nendstream");
        for (i, body) in [
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            page.into(),
            stream,
            font.into(),
        ]
        .into_iter()
        .enumerate()
        {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let table = out.len();
        out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
        offsets.iter().for_each(|o| out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes()));
        out.extend_from_slice(format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").as_bytes());
        out
    }

    fn deflated(bytes: impl Read) -> Vec<u8> {
        let mut out = Vec::new();
        flate2::read::ZlibEncoder::new(bytes, flate2::Compression::best()).read_to_end(&mut out).unwrap();
        out
    }

    #[test]
    fn pdf_files() {
        let content = b"BT /F1 24 Tf 72 700 Td (Quarterly budget summary) Tj ET";
        let (_root, path) = written("a.pdf", &pdf(content, ""));
        assert!(read_text(&path).unwrap().contains("Quarterly budget summary"));
        let (_root, path) = written("b.pdf", &pdf(&deflated(&content[..]), "/Filter /FlateDecode"));
        assert!(read_text(&path).unwrap().contains("Quarterly budget summary"));
        let (_root, path) = written("scan.pdf", &pdf(b"q Q", ""));
        assert!(format!("{:#}", read_text(&path).unwrap_err()).contains("scan"));
        let (_root, path) = written("bad.pdf", b"%PDF-1.4 nothing here");
        assert!(read_text(&path).is_err());
    }

    #[test]
    fn pdf_bombs_are_refused() {
        let bomb = deflated(io::repeat(b' ').take(200 << 20));
        assert!(bomb.len() < 1 << 20);
        let (_root, path) = written("bomb.pdf", &pdf(&bomb, "/Filter /FlateDecode"));
        assert!(format!("{:#}", read_text(&path).unwrap_err()).contains("safely"));
        let twice = deflated(&bomb[..]);
        let (_root, path) = written("twice.pdf", &pdf(&twice, "/Filter [/FlateDecode /FlateDecode]"));
        assert!(format!("{:#}", read_text(&path).unwrap_err()).contains("safely"));
    }

    #[test]
    fn folders_and_missing_files_are_explained() {
        let root = tempfile::tempdir().unwrap();
        assert!(read_text(root.path()).is_err());
        assert!(read_text(&root.path().join("none.txt")).is_err());
        assert!(reveal(&root.path().join("none.txt")).is_err());
    }
}
