use serde::{Deserialize, Serialize};

use super::apps::AppIndex;
use super::text::Token;
use super::{APP_NOUN, AUX, Intent, OPEN_STRONG, POLITE, QUESTION, has, is_negated, raw};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Pdf,
    Image,
    Video,
    Audio,
    Document,
    Spreadsheet,
    Presentation,
    Archive,
    Code,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileQuery {
    pub words: String,
    pub kind: Option<FileKind>,
    pub newest: bool,
}

const MAX_TOKENS: usize = 16;
const MAX_WORDS: usize = 8;

#[derive(Clone, Copy, PartialEq)]
enum Act {
    Find,
    WebFind,
    Where,
    Show,
    Open,
    Read,
}

fn kind_from_extension(ext: &str) -> Option<FileKind> {
    Some(match ext.to_ascii_lowercase().as_str() {
        "pdf" => FileKind::Pdf,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "svg" => FileKind::Image,
        "mp4" | "mkv" | "avi" | "mov" | "webm" => FileKind::Video,
        "mp3" | "wav" | "m4a" | "flac" | "ogg" => FileKind::Audio,
        "doc" | "docx" | "txt" | "rtf" | "odt" | "md" => FileKind::Document,
        "xls" | "xlsx" | "csv" | "ods" => FileKind::Spreadsheet,
        "ppt" | "pptx" | "odp" => FileKind::Presentation,
        "zip" | "rar" | "7z" | "tar" | "gz" => FileKind::Archive,
        "py" | "rs" | "js" | "ts" | "java" | "cpp" | "c" | "cs" | "go" | "html" | "css" | "json" | "ipynb" => FileKind::Code,
        _ => return None,
    })
}

fn kind_of(t: &Token, next: Option<&Token>) -> Option<(FileKind, bool)> {
    let t = Some(t);
    let before_file = next.is_some_and(is_file_noun);
    Some(if is!(t, "pdf pdfs pidief pidiyef") {
        (FileKind::Pdf, true)
    } else if is!(t, "screenshot screenshots skrinshot skrinshots") {
        (FileKind::Image, true)
    } else if is!(t, "photo photos foto tasveer tasveeren image images imej picture pictures pikchar pic pics") {
        (FileKind::Image, false)
    } else if is!(t, "video videos vidiyo vidio clip clips recording") {
        (FileKind::Video, false)
    } else if is!(t, "audio odiyo mp3") {
        (FileKind::Audio, false)
    } else if is!(t, "excel eksel spreadsheet spreadsheets xlsx xls csv") || is!(t, "sheet shit") && !before_file {
        (FileKind::Spreadsheet, true)
    } else if is!(t, "ppt pptx presentation presentations prejenteshan slides powerpoint") {
        (FileKind::Presentation, true)
    } else if is!(t, "document documents dokyument docx doc docs") || is!(t, "word vard") && before_file {
        (FileKind::Document, true)
    } else if is!(t, "zip rar archive") {
        (FileKind::Archive, true)
    } else if is!(t, "code script kod") && before_file {
        (FileKind::Code, true)
    } else if is!(t, "folder folders foldar") {
        (FileKind::Folder, true)
    } else {
        return None;
    })
}

fn is_file_noun(t: &Token) -> bool {
    is!(Some(t), "file files fail failen faail fayl document doc")
}

fn is_place_marker(t: Option<&Token>) -> bool {
    is!(t, "mein me men main mai par pe per se ke")
}

fn is_mine(t: Option<&Token>) -> bool {
    is!(t, "my mera meri mere apna apni apne")
}

fn is_ending(t: &Token) -> bool {
    has(&AUX, t) || has(&POLITE, t) || is!(Some(t), "batao bata banao bana dikhao dijie na")
}

fn strip_ending(mut ts: &[Token], more: bool) -> &[Token] {
    while let [rest @ .., last] = ts
        && (has(&AUX, last) || has(&POLITE, last) || more && is_ending(last))
    {
        ts = rest;
    }
    ts
}

fn request<'t>(text: &str, ts: &'t [Token]) -> Option<(Act, &'t [Token])> {
    let first = ts.first();
    if is!(first, "where") && is!(ts.get(1), "is are") && is_mine(ts.get(2)) {
        return Some((Act::Where, &ts[2..]));
    }
    if is!(first, "wheres") && is_mine(ts.get(1)) {
        return Some((Act::Where, &ts[1..]));
    }
    if is!(first, "read summarise summarize summary padho") {
        return Some((Act::Read, &ts[1..]));
    }
    let mut asked = ts;
    while let [t, rest @ ..] = asked
        && is!(Some(t), "give me a the short quick")
    {
        asked = rest;
    }
    if is!(asked.first(), "summary") && is!(asked.get(1), "of") {
        return Some((Act::Read, &asked[2..]));
    }
    if is!(first, "find locate dhundo dhund khojo khoj") {
        return Some((Act::Find, &ts[1..]));
    }
    if is!(first, "search sarch") {
        return Some((Act::WebFind, &ts[1..]));
    }
    if is!(first, "show dikhao") {
        return Some((Act::Show, &ts[1..]));
    }

    let whole = strip_ending(ts, false);
    if let [rest @ .., where_word, be] = ts
        && is!(Some(where_word), "kahan kidhar")
        && is!(Some(be), "hai hain he rakhi rakha")
    {
        return Some((Act::Where, rest));
    }
    let (last, rest) = whole.split_last()?;
    let last = Some(last);
    if rest.is_empty() {
        return None;
    }
    let first_opens = first.is_some_and(|t| has(&OPEN_STRONG, t));
    if is!(last, "dhundo dhundho dhund dhundna khojo khoj khojna find") {
        return Some((Act::Find, rest));
    }
    if is!(last, "search sarch") {
        return Some((Act::WebFind, rest));
    }
    if is!(last, "dikhao dikha dikhana dikhaiye dikhaao") {
        return Some((Act::Show, rest));
    }
    if is!(last, "padho padhna padhiye padhkar read summarise summarize") {
        return Some((Act::Read, rest));
    }
    if is!(last, "sunao suna") {
        if let [rest @ .., padh, ke] = rest
            && is!(Some(padh), "padh")
            && is!(Some(ke), "ke kar")
        {
            return Some((Act::Read, rest));
        }
        if let [rest @ .., padh] = rest
            && is!(Some(padh), "padhkar padhke")
        {
            return Some((Act::Read, rest));
        }
    }
    if last.is_some_and(|t| has(&OPEN_STRONG, t)) {
        return Some((Act::Open, rest));
    }
    if first_opens {
        return Some((Act::Open, &ts[1..]));
    }
    if let [rest @ .., noun] = strip_ending(ts, true)
        && is!(Some(noun), "summary samri saransh")
        && !rest.is_empty()
        && !text.trim_end().ends_with('?')
    {
        return Some((Act::Read, rest));
    }
    None
}

fn opens_an_app(ts: &[Token], apps: &AppIndex) -> bool {
    let mut ts = strip_ending(ts, false);
    while let [t, rest @ ..] = ts
        && has(&AUX, t)
    {
        ts = rest;
    }
    loop {
        let words: Vec<&str> = ts.iter().map(|t| t.key.as_str()).collect();
        if apps.resolve(&words).is_some() {
            return true;
        }
        match ts {
            [rest @ .., noun] if !rest.is_empty() && has(&APP_NOUN, noun) => ts = rest,
            _ => return false,
        }
    }
}

fn clean(word: &str) -> &str {
    word.strip_suffix("'s").or_else(|| word.strip_suffix("’s")).unwrap_or(word)
}

pub(super) fn files(text: &str, all: &[Token], ts: &[Token], apps: &AppIndex) -> Option<Intent> {
    if ts.len() < 2 || ts.len() > MAX_TOKENS || is_negated(text, ts) {
        return None;
    }
    let (act, mut ts) = request(text, ts)?;
    if ts.iter().any(|t| has(&QUESTION, t) && !is!(Some(t), "is")) {
        return None;
    }
    if is!(ts.first(), "me us mujhe") {
        ts = &ts[1..];
    }
    if is!(ts.first(), "a an some koi ek about up to source this that") {
        return None;
    }
    let online = ts.iter().any(|t| {
        is!(
            Some(t),
            "online google gugal internet intarnet youtube yutub web net website websites site editor converter software tutorial free"
        )
    });
    if online || act == Act::Open && opens_an_app(ts, apps) {
        return None;
    }

    let mine = all.iter().any(|t| is_mine(Some(t)));
    let mut kind: Option<(FileKind, bool)> = None;
    let mut file_noun = false;
    let mut newest = false;
    let mut on_device = false;
    let mut papers = false;
    let mut words: Vec<&str> = Vec::new();
    for (i, t) in ts.iter().enumerate() {
        let word = clean(raw(text, t));
        let (this, next) = (Some(t), ts.get(i + 1));
        let previous = i.checked_sub(1).and_then(|p| ts.get(p));
        if let Some((stem, ext)) = word.rsplit_once('.')
            && !stem.is_empty()
            && let Some(k) = kind_from_extension(ext)
        {
            kind = Some((k, true));
            words.push(stem);
            continue;
        }
        if let Some((k, strong)) = kind_of(t, next) {
            if kind.is_none_or(|(old, _)| old == FileKind::Folder) {
                kind = Some((k, strong));
            }
            if is!(this, "screenshot screenshots skrinshot skrinshots") {
                words.push(word.strip_suffix('s').unwrap_or(word));
            }
            continue;
        }
        if is_file_noun(t) {
            file_noun = true;
            continue;
        }
        let latest = is!(this, "latest newest recent letest aakhri aakhiri last")
            || is!(this, "nayi naya naye")
            || word == "नई"
            || is!(this, "new nai") && is!(previous, "sabse");
        if latest {
            newest = true;
            continue;
        }
        let device = is!(this, "laptop laiptop computer kampyutar kanpyutar kampyuter pc system sistam device");
        if device && (is_place_marker(next) || is!(previous, "my in on this mere is")) {
            on_device = true;
            continue;
        }
        let filler = is_mine(this)
            || has(&POLITE, t)
            || has(&AUX, t)
            || is!(
                this,
                "wala wali wale vaale named called name naam mein me men main mai se ki ka ke on in inside of from for with par pe per this that is us andar out loud sabse all saari saare sab a an and aur most"
            );
        if filler {
            continue;
        }
        papers |=
            is!(this, "resume rijyume rijyum cv invoice receipt marksheet certificate passport aadhaar aadhar syllabus assignment thesis");
        words.push(word);
    }

    let noun = kind.is_some() || file_noun;
    let strong = file_noun || kind.is_some_and(|(_, s)| s);
    let personal = mine
        && !words.is_empty()
        && !ts.iter().any(|t| {
            is!(Some(t), "phone fon mobile keys key chabi location way ip glasses chashma wallet friend dost job naukri car gaadi number")
        });
    let kind = kind.map(|(k, _)| k);
    let named = !words.is_empty();
    let allowed = match act {
        Act::Find => noun || on_device && named || personal,
        Act::WebFind => strong || on_device && named || personal,
        Act::Where | Act::Show => noun,
        Act::Open => noun || papers,
        Act::Read => {
            (file_noun || papers || kind.is_some())
                && !matches!(kind, Some(FileKind::Image | FileKind::Video | FileKind::Audio | FileKind::Folder | FileKind::Archive))
        }
    };
    if !allowed || words.len() > MAX_WORDS || !named && !newest && (kind.is_none() || kind == Some(FileKind::Folder)) {
        return None;
    }
    let query = FileQuery { words: words.join(" "), kind, newest };
    Some(match act {
        Act::Read if named || newest => Intent::ReadFile(query),
        Act::Read => return None,
        Act::Open if named || newest => Intent::OpenFile(query),
        Act::Show if newest => Intent::OpenFile(query),
        _ => Intent::FindFile(query),
    })
}

fn ordinal(t: &Token) -> Option<usize> {
    let t = Some(t);
    let names = [
        is!(t, "first pehla pehli pahla pahli pehle 1st"),
        is!(t, "second dusra dusri doosra doosri dusre 2nd"),
        is!(t, "third teesra teesri tisra tisri teesre 3rd"),
        is!(t, "fourth chautha chauthi chauthe 4th"),
        is!(t, "fifth paanchva paanchvi panchwa panchwi 5th"),
        is!(t, "sixth chhatha chhathi chhata 6th"),
        is!(t, "seventh saatva saatvi satwa 7th"),
        is!(t, "eighth aathva aathvi athwa 8th"),
        is!(t, "ninth nauva nauvi nauwa 9th"),
        is!(t, "tenth dasva dasvi daswa 10th"),
    ];
    (1..).zip(names).find(|(_, hit)| *hit).map(|(n, _)| n)
}

pub(super) fn open_result(text: &str, ts: &[Token]) -> Option<Intent> {
    let body = strip_ending(ts, false);
    let opens = |t: &Token| has(&OPEN_STRONG, t) || is!(Some(t), "dikhao dikha show");
    if ts.len() > 8 || is_negated(text, ts) || !(ts.first().is_some_and(opens) || body.last().is_some_and(opens)) {
        return None;
    }
    let mut chosen = None;
    let mut numbered = false;
    let mut bare = false;
    for t in ts {
        if let Some(n) = ordinal(t).filter(|_| chosen.is_none()) {
            chosen = Some(n);
            numbered = true;
        } else if let Some(n) = super::numbers::digits(raw(text, t)).filter(|n| (1.0..=50.0).contains(n) && n.fract() == 0.0) {
            if chosen.is_some() {
                return None;
            }
            chosen = Some(n as usize);
            bare = true;
        } else if is!(Some(t), "number nambar no wala wali wale vaala option result item") {
            numbered = true;
        } else if chosen.is_none()
            && numbered
            && let Some(n) = super::numbers::word_number(raw(text, t), &t.key).filter(|n| (1..=50).contains(n))
        {
            chosen = usize::try_from(n).ok();
        } else if !(opens(t) || has(&AUX, t) || has(&POLITE, t) || is!(Some(t), "one file fail result from list")) {
            return None;
        }
    }
    chosen.filter(|_| numbered || bare && ts.len() <= 4).map(Intent::OpenResult)
}
