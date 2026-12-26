use std::collections::HashSet;
use std::sync::LazyLock;

type Vocab = LazyLock<HashSet<String>>;

macro_rules! is {
    ($token:expr, $words:literal) => {{
        static WORDS: std::sync::LazyLock<std::collections::HashSet<String>> =
            std::sync::LazyLock::new(|| $words.split_whitespace().map(crate::nlu::text::fold).collect());
        let token: Option<&crate::nlu::text::Token> = $token;
        token.is_some_and(|t| WORDS.contains(&t.key))
    }};
}

pub mod apps;
mod calc;
mod controls;
mod files_query;
mod lists;
mod numbers;
pub mod text;

pub use files_query::{FileKind, FileQuery};

use apps::{App, AppIndex};
use text::{Token, fold, tokenize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Shutdown,
    Restart,
    Sleep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Open(App),
    Close(App),
    UnknownTarget { name: String },
    VolumeUp,
    VolumeDown,
    SetVolume(u8),
    Mute,
    BrightnessUp,
    BrightnessDown,
    SetBrightness(u8),
    Screenshot,
    Lock,
    ShowDesktop,
    Power(PowerAction),
    SystemStatus,
    Remember(String),
    Recall,
    Forget(String),
    Teach { name: String, steps: Vec<String> },
    FindFile(FileQuery),
    OpenFile(FileQuery),
    ReadFile(FileQuery),
    OpenResult(usize),
    Calculate { expression: String, result: String },
    Weather(Option<String>),
    Play(Option<String>),
    Search(String),
    Pause,
    Resume,
    Next,
    Previous,
    Time,
    Date,
    DateTime,
    StopTalking,
    Yes,
    No,
    Chat,
}

macro_rules! vocab {
    ($($name:ident = $words:literal;)*) => {
        $(static $name: Vocab = LazyLock::new(|| $words.split_whitespace().map(fold).collect());)*
    };
}

vocab! {
    MURMUR = "ok okay haan han ha hmm hm mm uh um oh ah aah yeah yes yep ya right sure no nahi nahin na ji theek thik hai ho accha achha acha
        bas arre are arey sir bhai yaar wow nice hello hi so well";
    POLITE = "nova jarvis jarwis please plz pls sir zara jara hey ok okay bhai yaar bro kindly mere liye for me kripya now abhi";
    AUX = "karo kar kare karna karke kardo kijiye kijie do de den dena dedo dijiye dijie lo le lena bhi ko to na hai ab the my mera meri up";
    QUESTION = "how why what who whom whose when where which whats does did is are was were am will would should shall
        explain describe define meaning means kaise kaisa kaisi kyun kyon kyu kab kahan kidhar kaun kaunsa kisne kisko matlab";
    APP_NOUN = "app application folder ep eplikeshan foldar program software window";

    OPEN = "open opan kholo khol kholna kholie kholiye kholdo khole launch lonch start run chalao chala chalana chalu";
    OPEN_STRONG = "open opan kholo khol kholna kholie kholiye kholdo launch lonch";
    CLOSE = "close kloz band kill quit exit hatao";

    PLAY = "play ple bajao bajaao baja bajana bajaiye bajado sunao suna sunana sunaiye sunado";
    RUN_MEDIA = "chalao chala chalana lagao laga";
    ANYTHING = "koi kuch kuchh any some something anything";
    MUSIC = "gaana gaane gana gane song songs music myujik myuzik sangit sangeet geet playlist plelist track tune saung song";
    FILLER = "koi kuch bhi sa si se ek a an the any some something anything good nice achha acha achhe acche badhiya badiya mast
        nahi nahin bas chalo ab random mujhe muje mood";
    NOT_MUSIC = "joke jokes chutkula chutkule kahani story shayari kavita poem news khabar samachar jok nyuz riddle paheli";

    VOLUME = "volume volyum awaaz avaj aavaz sound saund";
    RAISE = "up badhao badha badhana badhaiye increase raise tez louder ap jyada zyada";
    LOWER = "down kam ghatao ghata decrease lower reduce dhima dhimi dhime dheere halka halki low slow quieter daun";
    LEVEL_GLUE = "the my thoda thodi little bit a turn make it system pc ki ka ko aur more please karo kar do dena de";
    MUTE = "mute myut unmute";
    SHOT = "screenshot skrinshot skrinsot";
    DEVICE = "pc computer kampyutar kanpyutar kampyuter kanpyuter laptop laiptop screen skrin system sistam device desktop workstation";
    LOCK = "lock lok";

    PAUSE = "pause poj paus ruko roko rok ruk";
    STOP = "stop band rok roko";
    RESUME = "resume rijyum unpause continue";
    AGAIN = "fir phir wapas vapas dobara";
    NEXT = "next agla agli agala agali agale skip skip nekst";
    PREV = "previous prev pichla pichli pichle pichhala pichhali pichhale pichhla last";
    MEDIA_GLUE = "the this that karo kar do dena de song songs track gaana gaane gana music myujik video play ple bajao baja sunao
        suna chalao chala wala vala se please ko go to a";

    TIME = "time taim samay waqt vakt baje";
    DATE = "date tarikh tareekh day din det vaar";
    CLOCK_GLUE = "what whats is it the now current currently right kya kitne kitna kitane kitana hai hain he hua ho raha rahe abhi batao bata bataiye
        do de tell me please aaj today todays aj ka ki ke kaun kaunsa kaunsi konsa konsi kon sa si of and aur zara karo check";

    REMEMBER_VERB = "rakho rakhna rakh rakhiye rakhlo";

    BRIGHT = "brightness braitnes braitnas roshni raushni";
    ALL_THINGS = "all everything sab sabhi saari saare saara sabko";
    STATUS_NOUN = "battery baitri bettery charge charging carjing cpu ram memory storage storej disk uptime";
    QUANTITY = "kitni kitna kitne kitani kitana kitane status stetas level percent percentage pratishat usage used use left remaining bachi bacha bache check show dikhao batao bata much free khali";
    STATUS_GLUE = "what whats is the my mera meri mere how of on in mein me men ka ki ke hai hain he ho rahi raha rahe kya abhi current currently space full
        karo kar do de tell and aur health haal performance pe par";
}

pub fn is_murmur(text: &str) -> bool {
    let tokens = tokenize(text);
    tokens.len() <= 4 && tokens.iter().all(|t| has(&MURMUR, t))
}

fn has(set: &Vocab, t: &Token) -> bool {
    set.contains(&t.key)
}

fn any(set: &Vocab, ts: &[Token]) -> bool {
    ts.iter().any(|t| has(set, t))
}

fn cut<'a>(text: &'a str, ts: &[Token]) -> &'a str {
    match (ts.first(), ts.last()) {
        (Some(a), Some(b)) => &text[a.start..b.end],
        _ => "",
    }
}

fn raw<'a>(text: &'a str, t: &Token) -> &'a str {
    &text[t.start..t.end]
}

fn is_negated(text: &str, ts: &[Token]) -> bool {
    ts.iter().any(|t| matches!(raw(text, t).to_lowercase().as_str(), "mat" | "मत" | "don't" | "don’t" | "dont" | "not" | "never"))
}

pub fn parse(text: &str, apps: &AppIndex) -> Intent {
    let all = tokenize(text);
    if let Some(i) = lists::answer(text, &all) {
        return i;
    }
    let mut ts = trim(&all);
    if is!(ts.first(), "can could will would") && is!(ts.get(1), "you u") || is!(ts.first(), "kya") && is!(ts.get(1), "aap tum") {
        ts = trim(&ts[2..]);
    }
    if ts.is_empty() {
        return Intent::Chat;
    }
    let negated = is_negated(text, ts);

    let found = teach(text, ts)
        .or_else(|| memory(text, ts))
        .or_else(|| forget(text, ts))
        .or_else(|| lesson(text, ts))
        .or_else(|| files_query::open_result(text, ts))
        .or_else(|| files_query::files(text, &all, ts, apps))
        .or_else(|| search(text, ts))
        .or_else(|| clock(&all))
        .or_else(|| calc::calculate(text))
        .or_else(|| lists::weather(text, ts))
        .or_else(|| controls::status(ts));
    if let Some(i) = found {
        return i;
    }
    if any(&QUESTION, ts) {
        return Intent::Chat;
    }
    let act = if negated { None } else { controls::controls(text, ts) };
    act.or_else(|| transport(ts))
        .or_else(|| play(text, ts))
        .or_else(|| if negated { None } else { open_close(text, ts, apps) })
        .unwrap_or(Intent::Chat)
}

fn trim(mut ts: &[Token]) -> &[Token] {
    while let [first, rest @ ..] = ts
        && has(&POLITE, first)
    {
        ts = rest;
    }
    while let [rest @ .., last] = ts
        && has(&POLITE, last)
    {
        ts = rest;
    }
    ts
}

fn trim_aux(mut ts: &[Token]) -> &[Token] {
    while let [rest @ .., last] = ts
        && (has(&AUX, last) || has(&POLITE, last))
    {
        ts = rest;
    }
    ts
}

fn teach(text: &str, ts: &[Token]) -> Option<Intent> {
    let ends_clause = |t: &Token| text[t.end..].trim_start().starts_with([',', ':', ';']);
    let (name, rest) = if is!(ts.first(), "when whenever") && is!(ts.get(1), "i") && is!(ts.get(2), "say tell") {
        let body = &ts[3..];
        let cut_at = body.iter().position(|t| ends_clause(t) || is!(Some(t), "then"))?;
        let then = is!(body.get(cut_at), "then");
        (&body[..if then { cut_at } else { cut_at + 1 }], &body[cut_at + 1..])
    } else if is!(ts.first(), "jab") && is!(ts.get(1), "main mai me mein hum") {
        let body = &ts[2..];
        let said = body.iter().position(|t| is!(Some(t), "bolun bolu boloon bolunga kahun kahu kahoon kahunga bolen kahen"))?;
        let after = if is!(body.get(said + 1), "to toh tab tho") { said + 2 } else { said + 1 };
        (&body[..said], body.get(after..)?)
    } else {
        return None;
    };
    let rest = if is!(rest.first(), "then you please") { &rest[1..] } else { rest };
    if name.is_empty() || rest.is_empty() {
        return None;
    }
    let mut steps = Vec::new();
    let mut from = 0;
    for (index, token) in rest.iter().enumerate() {
        let joins = is!(Some(token), "and aur then phir fir");
        if joins {
            if index > from {
                steps.push(cut(text, &rest[from..index]).to_string());
            }
            from = index + 1;
        } else if ends_clause(token) {
            steps.push(cut(text, &rest[from..=index]).to_string());
            from = index + 1;
        }
    }
    if from < rest.len() {
        steps.push(cut(text, &rest[from..]).to_string());
    }
    (!steps.is_empty()).then(|| Intent::Teach { name: cut(text, name).to_string(), steps })
}

fn forget(text: &str, ts: &[Token]) -> Option<Intent> {
    let mut rest = if is!(ts.first(), "forget") {
        &ts[1..]
    } else if let [body @ .., a, b] = ts
        && is!(Some(a), "bhool bhul")
        && is!(Some(b), "jao ja jaiye jaao")
    {
        body
    } else {
        return None;
    };
    while is!(rest.first(), "that about the one what i you said told everything all wali wala baat jo maine") {
        rest = &rest[1..];
    }
    while is!(rest.last(), "ko wali wala baat vali") {
        rest = &rest[..rest.len() - 1];
    }
    let words = cut(text, rest);
    let clear = rest.iter().any(|t| t.key.chars().count() >= 3) && !is!(rest.first(), "it this") && !text.trim_end().ends_with('?');
    clear.then(|| Intent::Forget(words.to_string()))
}

fn lesson(text: &str, ts: &[Token]) -> Option<Intent> {
    let asks = ts.last().is_some_and(|t| has(&QUESTION, t)) || text.trim_end().ends_with('?');
    if ts.len() < 4 || asks {
        return None;
    }
    let plays = trim_aux(ts).last().is_some_and(|t| has(&PLAY, t));
    let english = is!(ts.first(), "always never") && !is!(ts.get(1), "mind") && !plays
        || is!(ts.first(), "from") && is!(ts.get(1), "now") && is!(ts.get(2), "on onwards")
        || is!(ts.first(), "next every") && is!(ts.get(1), "time")
        || is!(ts.first(), "dont") && is!(ts.get(1), "use")
        || is!(ts.first(), "do") && is!(ts.get(1), "not") && is!(ts.get(2), "use");
    let hindi = is!(ts.first(), "hamesha")
        || is!(ts.first(), "aage ab") && is!(ts.get(1), "se")
        || is!(ts.first(), "agli har") && is!(ts.get(1), "baar bar");
    let forbids = ts
        .windows(2)
        .any(|w| is!(Some(&w[0]), "use istemal istemaal") && is!(Some(&w[1]), "mat") || is!(Some(&w[0]), "mat") && is!(Some(&w[1]), "use"));
    (english || hindi || forbids).then(|| Intent::Remember(cut(text, ts).to_string()))
}

fn memory(text: &str, ts: &[Token]) -> Option<Intent> {
    let fact = |rest: &[Token]| {
        let rest = if is!(rest.first(), "ki that ke") { &rest[1..] } else { rest };
        let s = cut(text, rest);
        let asks = rest.last().is_some_and(|t| has(&QUESTION, t)) || text.trim_end().ends_with('?');
        (s.chars().count() >= 3 && !asks).then(|| Intent::Remember(s.to_string()))
    };
    let yaad = |t: Option<&Token>| is!(t, "yaad");

    if is!(ts.first(), "remember") {
        return fact(&ts[1..]);
    }
    if is!(ts.first(), "note") && is!(ts.get(1), "karo kar down") {
        let n = if is!(ts.get(2), "lo do") { 3 } else { 2 };
        return fact(&ts[n..]);
    }
    if yaad(ts.first()) && ts.get(1).is_some_and(|t| has(&REMEMBER_VERB, t)) {
        let n = if is!(ts.get(2), "lo na le") { 3 } else { 2 };
        return fact(&ts[n..]);
    }
    if let Some(p) = ts.iter().position(|t| yaad(Some(t)))
        && p > 0
        && ts.get(p + 1).is_some_and(|t| has(&REMEMBER_VERB, t))
        && trim_aux(&ts[p + 2..]).is_empty()
    {
        return fact(if is!(ts.get(p - 1), "ye yeh ko") { &ts[..p - 1] } else { &ts[..p] });
    }

    let recall = match ts.iter().position(|t| yaad(Some(t))) {
        Some(p) => p > 0 && is!(ts.get(p - 1), "kya") && is!(ts.get(p + 1), "hai he") && p + 2 == ts.len(),
        None => {
            static PHRASES: LazyLock<HashSet<String>> = LazyLock::new(|| {
                [
                    "what do you remember",
                    "show memories",
                    "show your memories",
                    "show memory",
                    "show my memories",
                    "what do you remember about me",
                ]
                .iter()
                .map(|p| p.split(' ').map(fold).collect::<Vec<_>>().join(" "))
                .collect()
            });
            ts.len() <= 6 && PHRASES.contains(&ts.iter().map(|t| t.key.as_str()).collect::<Vec<_>>().join(" "))
        }
    };
    recall.then_some(Intent::Recall)
}

fn search(text: &str, ts: &[Token]) -> Option<Intent> {
    let query = |q: &[Token]| {
        let s = cut(text, q);
        (s.chars().count() >= 2).then(|| Intent::Search(s.to_string()))
    };
    let karo = |t: Option<&Token>| is!(t, "karo kar karna kardo");

    let mut n = if is!(ts.first(), "search sarch dhundo dhundho khojo") {
        1
    } else if is!(ts.first(), "google gugal") && karo(ts.get(1)) || is!(ts.first(), "look") && is!(ts.get(1), "up") {
        2
    } else {
        0
    };
    if n > 0 {
        while is!(ts.get(n), "karo kar do for ki about") {
            n += 1;
        }
        return query(ts.get(n..)?);
    }
    let body = trim_aux(ts);
    let (last, rest) = body.split_last()?;
    let ends = is!(Some(last), "dhundo dhundho khojo") || body.len() < ts.len() && is!(Some(last), "search sarch google gugal");
    if ends { query(trim_aux(rest)) } else { None }
}

fn clock(ts: &[Token]) -> Option<Intent> {
    let (time, date) = (any(&TIME, ts), any(&DATE, ts));
    if !(time || date) || !ts.iter().all(|t| has(&TIME, t) || has(&DATE, t) || has(&CLOCK_GLUE, t) || has(&POLITE, t)) {
        return None;
    }
    Some(match (time, date) {
        (true, true) => Intent::DateTime,
        (true, false) => Intent::Time,
        _ => Intent::Date,
    })
}

fn transport(ts: &[Token]) -> Option<Intent> {
    let only = |set: &Vocab| ts.iter().all(|t| has(set, t) || has(&MEDIA_GLUE, t));
    let music = any(&MUSIC, ts);
    if any(&AGAIN, ts) && only(&AGAIN) || any(&RESUME, ts) && only(&RESUME) {
        return Some(Intent::Resume);
    }
    if any(&PAUSE, ts) && only(&PAUSE) || music && any(&STOP, ts) && only(&STOP) {
        return Some(Intent::Pause);
    }
    if any(&NEXT, ts) && only(&NEXT) {
        return Some(Intent::Next);
    }
    if any(&PREV, ts) && only(&PREV) {
        return Some(Intent::Previous);
    }
    None
}

fn play(text: &str, ts: &[Token]) -> Option<Intent> {
    let first = ts.first().is_some_and(|t| has(&PLAY, t));
    let body = trim_aux(ts);
    let last = body.last().is_some_and(|t| has(&PLAY, t) || any(&MUSIC, ts) && has(&RUN_MEDIA, t));
    let rest = if last {
        &body[..body.len() - 1]
    } else if first {
        let mut r = &ts[1..];
        while r.first().is_some_and(|t| is!(Some(t), "do karo kar de")) {
            r = &r[1..];
        }
        r
    } else {
        return None;
    };
    if any(&NOT_MUSIC, rest) {
        return None;
    }
    let anything = match rest {
        [.., a, b] => has(&ANYTHING, a) && is!(Some(b), "bhi") || has(&ANYTHING, b),
        [a] => has(&ANYTHING, a),
        [] => true,
    };
    if anything || rest.iter().all(|t| has(&FILLER, t) || has(&MUSIC, t) || has(&AUX, t)) {
        return Some(Intent::Play(None));
    }
    let mut q = rest;
    if let [head @ .., glue, noun] = q
        && has(&MUSIC, noun)
        && is!(Some(glue), "ke ka ki")
        && !head.is_empty()
    {
        q = head;
    }
    Some(Intent::Play(Some(cut(text, q).to_string())))
}

fn open_close(text: &str, ts: &[Token], apps: &AppIndex) -> Option<Intent> {
    let body = trim_aux(ts);
    let verb = |t: &Token| has(&OPEN, t) || has(&CLOSE, t);
    let (verb, target, leading) = if body.last().is_some_and(verb) && body.len() > 1 {
        (body.last()?, &body[..body.len() - 1], false)
    } else if ts.first().is_some_and(verb) {
        (ts.first()?, &ts[1..], true)
    } else {
        return None;
    };
    let target = trim_aux(target);
    let mut target = if target.first().is_some_and(|t| has(&AUX, t)) { &target[1..] } else { target };
    let closing = has(&CLOSE, verb);

    let resolve = |t: &[Token]| {
        let words: Vec<&str> = t.iter().map(|t| t.key.as_str()).collect();
        apps.resolve(&words).cloned()
    };
    let mut found = resolve(target);
    while found.is_none() && target.len() > 1 && target.last().is_some_and(|t| has(&APP_NOUN, t)) {
        target = &target[..target.len() - 1];
        found = resolve(target);
    }
    if let Some(app) = found {
        return Some(if closing { Intent::Close(app) } else { Intent::Open(app) });
    }
    let explicit = has(&OPEN_STRONG, verb) || closing && leading;
    let named = !target.is_empty() && target.len() <= 3 && target.iter().any(|t| t.key.chars().count() >= 3);
    if closing
        && leading
        && named
        && !target.iter().any(|t| is!(Some(t), "it this that everything all sab kuch yeh ye isko isse usko use window tab a an the"))
    {
        return Some(Intent::Close(App::running(cut(text, target))));
    }
    let article = is!(target.first(), "a an to up source") || target.iter().any(|t| is!(Some(t), "kya"));
    (explicit && !target.is_empty() && target.len() <= 3 && !article).then(|| Intent::UnknownTarget { name: cut(text, target).to_string() })
}
