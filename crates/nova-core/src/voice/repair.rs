use std::collections::HashSet;
use std::sync::LazyLock;

use crate::nlu::apps::AppIndex;
use crate::nlu::text::{Token, fold, tokenize};
use crate::nlu::{Intent, parse};

const MAX_WORDS: usize = 8;
const MAX_COST_PER_LETTER: f32 = 0.27;
const MAX_OPTIONS: usize = 3;
const MAX_PHRASES: usize = 24;
const VOWEL_SWAP: f32 = 0.15;
const VOWEL_GAP: f32 = 0.3;
const NEAR_SOUND: f32 = 0.35;
const JOIN: f32 = 0.2;
const SLIP: f32 = 0.4;
const MERGE: f32 = 0.7;

type Phrase = (f32, String);

const WORDS: &str = "open kholo khol chalao chalu karo kar kardo band close awaaz volume badhao badha kam zyada tez dheere mute
    roko ruko pause play bajao baja gaana song music agla pichla next previous lagao laga set
    das paanch screenshot lo le time kitne kitna baje kya hai hain kaun kaunsa sa din date aaj tareekh brightness battery
    do de dikhao dhoondo file mausam lock screen notepad chrome google youtube whatsapp calculator settings
    edge telegram spotify instagram facebook gmail word excel paint ka ki ko koi";

const KEEP: &str = "mujhe mujhse tum tumhe tumko main mera meri mere aap aapko hum kaise kaisa kaisi kyun kab kahan kisne kisko
    kahani joke shayari kal parso bahut accha acha theek thik nahi nahin haan khana nind neend raha rahi rahe hota hoti hoon ho tha thi
    kuch sab log dost mummy papa bhai baat bolo bata batao samjhao likho karoge karna chahiye jaana aana dena lena gift
    what who why when where how which is are was were am i you me my your we they it the a an of in on for to and or not
    do does did can could will would should tell about explain write make help good night morning thank thanks feeling low world
    kavita mood kharab saaf ganda film movie match team ladka ladki naam ghar bahar andar upar neeche paani chai roti pyaar gussa
    problem idea code photo phone paisa paise kitaab school college office doctor dawai garmi sardi baarish subah shaam raat dopahar
    zindagi duniya desh sheher gaadi train bus kapde rang achha bura sundar mazaa hasna rona sona khelna padhna likhna seekhna
    cup sky blue black learn love like know think want need story life work money food day
    timer alarm reminder reminders remind minute minutes min second seconds ghanta ghante hour hours yaad dila dilao dilana todo task";

static KEPT: LazyLock<HashSet<String>> = LazyLock::new(|| KEEP.split_whitespace().map(fold).collect());

struct Word {
    text: &'static str,
    key: Vec<char>,
}

static VOCABULARY: LazyLock<Vec<Word>> =
    LazyLock::new(|| WORDS.split_whitespace().map(|text| Word { text, key: fold(text).chars().collect() }).collect());

fn in_present(text: &str) -> String {
    const TOLD: &[(&str, &str)] = &[
        ("turned", "turn"),
        ("opened", "open"),
        ("closed", "close"),
        ("played", "play"),
        ("increased", "increase"),
        ("decreased", "decrease"),
    ];
    let (first, rest) = text.split_once(' ').unwrap_or((text, ""));
    match TOLD.iter().find(|(told, _)| first.eq_ignore_ascii_case(told)) {
        Some((_, now)) => format!("{now} {rest}"),
        None => text.to_string(),
    }
}

pub fn repair(heard: &str, apps: &AppIndex) -> String {
    let understood = parse(heard, apps);
    let budget = match understood {
        Intent::Chat | Intent::UnknownTarget { .. } => f32::MAX,
        Intent::Play(Some(_)) => SLIP,
        _ => return heard.to_string(),
    };
    let spaced = in_present(&heard.replace(['-', '_'], " "));
    if spaced != heard && improves(&understood, &parse(&spaced, apps)) {
        return spaced;
    }
    let tokens = tokenize(&spaced);
    if tokens.is_empty() || tokens.len() > MAX_WORDS {
        return heard.to_string();
    }
    segmentations(&spaced, &tokens)
        .into_iter()
        .filter(|(cost, _)| *cost <= budget)
        .map(|(_, phrase)| phrase.trim_start().to_string())
        .find(|phrase| improves(&understood, &parse(phrase, apps)))
        .unwrap_or_else(|| heard.to_string())
}

fn segmentations(spaced: &str, tokens: &[Token]) -> Vec<Phrase> {
    let mut reached: Vec<Vec<Phrase>> = vec![Vec::new(); tokens.len() + 1];
    reached[0].push((0.0, String::new()));
    for at in 0..tokens.len() {
        let mut from = std::mem::take(&mut reached[at]);
        from.sort_by(|a, b| a.0.total_cmp(&b.0));
        from.truncate(MAX_PHRASES);
        let mut alone = nearest(&tokens[at].key);
        if alone.is_empty() {
            alone.push((0.0, spaced[tokens[at].start..tokens[at].end].to_string()));
        }
        extend(&mut reached[at + 1], &from, &alone);
        if let Some(next) = tokens.get(at + 1) {
            let ordinary = KEPT.contains(&tokens[at].key) || KEPT.contains(&next.key);
            let joined: Vec<Phrase> = nearest(&format!("{}{}", tokens[at].key, next.key))
                .into_iter()
                .filter(|(cost, words)| !ordinary || *cost <= MERGE && !words.contains(' '))
                .map(|(cost, words)| (cost + JOIN, words))
                .collect();
            extend(&mut reached[at + 2], &from, &joined);
        }
    }
    let mut phrases = reached.pop().unwrap_or_default();
    phrases.sort_by(|a, b| a.0.total_cmp(&b.0));
    phrases.truncate(MAX_PHRASES);
    phrases
}

fn extend(into: &mut Vec<Phrase>, from: &[Phrase], options: &[Phrase]) {
    into.extend(from.iter().flat_map(|(cost, phrase)| options.iter().map(move |(extra, word)| (cost + extra, format!("{phrase} {word}")))));
}

fn improves(before: &Intent, after: &Intent) -> bool {
    match (before, after) {
        (Intent::Play(_), after) => matches!(after, Intent::Next | Intent::Previous),
        (_, after) => is_safe(after),
    }
}

fn is_safe(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::Open(_)
            | Intent::Close(_)
            | Intent::VolumeUp
            | Intent::VolumeDown
            | Intent::SetVolume(_)
            | Intent::Mute
            | Intent::BrightnessUp
            | Intent::BrightnessDown
            | Intent::SetBrightness(_)
            | Intent::Screenshot
            | Intent::SystemStatus
            | Intent::Weather(_)
            | Intent::Play(_)
            | Intent::Pause
            | Intent::Resume
            | Intent::Next
            | Intent::Previous
            | Intent::Time
            | Intent::Date
            | Intent::DateTime
    )
}

fn nearest(key: &str) -> Vec<(f32, String)> {
    if KEPT.contains(key) {
        return Vec::new();
    }
    let key: Vec<char> = key.chars().collect();
    if key.len() < 2 || key.iter().any(char::is_ascii_digit) {
        return Vec::new();
    }
    let mut options: Vec<(f32, String)> = VOCABULARY.iter().map(|w| (distance(&key, &w.key), w.text.to_string())).collect();
    if let Some(exact) = options.iter().position(|o| o.0 == 0.0) {
        return vec![options.swap_remove(exact)];
    }
    if key.len() >= 5 {
        for split in 2..key.len() - 1 {
            let (left, right) = key.split_at(split);
            let (a, b) = (closest(left), closest(right));
            options.push((a.0 + b.0 + VOWEL_SWAP, format!("{} {}", a.1, b.1)));
        }
    }
    let budget = MAX_COST_PER_LETTER * key.len() as f32;
    options.retain(|o| o.0 < budget);
    options.sort_by(|a, b| a.0.total_cmp(&b.0));
    options.truncate(MAX_OPTIONS);
    options
}

fn closest(part: &[char]) -> (f32, &'static str) {
    VOCABULARY.iter().map(|w| (distance(part, &w.key), w.text)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((f32::MAX, ""))
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn swap(a: char, b: char) -> f32 {
    const GROUPS: [&str; 7] = ["kg", "td", "dr", "pb", "bv", "sjc", "nm"];
    if a == b {
        0.0
    } else if is_vowel(a) && is_vowel(b) {
        VOWEL_SWAP
    } else if GROUPS.iter().any(|g| g.contains(a) && g.contains(b)) {
        NEAR_SOUND
    } else {
        1.0
    }
}

fn gap(c: char) -> f32 {
    if is_vowel(c) { VOWEL_GAP } else { 1.0 }
}

fn distance(a: &[char], b: &[char]) -> f32 {
    let mut previous: Vec<f32> = std::iter::once(0.0)
        .chain(b.iter().scan(0.0, |sum, c| {
            *sum += gap(*c);
            Some(*sum)
        }))
        .collect();
    for x in a {
        let mut row = vec![previous[0] + gap(*x)];
        for (j, y) in b.iter().enumerate() {
            row.push((previous[j] + swap(*x, *y)).min(previous[j + 1] + gap(*x)).min(row[j] + gap(*y)));
        }
        previous = row;
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_spellings_become_commands() {
        let apps = AppIndex::default();
        let mut wrong = Vec::new();
        for (heard, meant) in [
            ("Notpad Bandkaru", "notepad band karo"),
            ("Avaas Badao", "awaaz badhao"),
            ("Aavas Bhadhao", "awaaz badhao"),
            ("आवास बड़ाओ", "awaaz badhao"),
            ("Google Chrome Open-Karoo", "google chrome open karo"),
            ("Gana Roku", "gaana roko"),
            ("VOLUME CUMCORO", "volume kam karo"),
            ("VOLUME BADHOW", "volume badhao"),
            ("कितने बचे है?", "kitne baje hai"),
            ("KITNE BAJEE HEN", "kitne baje hain"),
            ("WhatsApp, Kolo", "whatsapp kholo"),
            ("वाट्साब कोलो", "whatsapp kholo"),
            ("Screen shotlo.", "screenshot lo"),
            ("Avaaz di rekaro.", "awaaz dheere karo"),
            ("Bichla gana chalao.", "pichla gaana chalao"),
            ("close not bad.", "close notepad"),
            ("Turned down the volume.", "turn down the volume"),
        ] {
            let fixed = repair(heard, &apps);
            if parse(&fixed, &apps) != parse(meant, &apps) {
                wrong.push(format!("{heard} -> {fixed}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn conversation_is_left_alone() {
        let apps = AppIndex::default();
        let mut changed = Vec::new();
        for said in [
            "tum kaise ho",
            "mujhe ek kahani sunao",
            "what is the capital of france",
            "mera dost kal aayega",
            "tell me about black holes",
            "kya tum mujhse baat karoge",
            "main aaj bahut thak gaya hoon",
            "why is the sky blue",
            "अच्छा ठीक है",
            "मुझे नींद आ रही है",
            "how do i learn rust",
            "thank you so much",
            "good night",
            "bahut badhiya",
            "khana kya banau aaj",
            "who won the world cup",
            "mummy ko kya gift doon",
            "computer slow kyun hota hai",
            "gym jaana chahiye ya nahi",
            "i am feeling low",
            "that is not bad",
            "chai timer 5 minute",
            "maggi ka timer 2 minute",
            "10 minute ka timer laga do",
            "kal subah 8 baje yaad dilana",
            "set a timer for 5 minutes",
            "play believer",
            "arijit singh ka gaana chalao",
            "kal ka match kaisa tha",
            "tum kitne saal ke ho",
            "ek kavita sunao",
            "screen saaf kaise karein",
            "mera mood kharab hai",
            "ghar mein sab kaise hain",
            "meri gaadi start nahi ho rahi",
            "ek acchi si film batao",
            "kal school ki chutti hai",
            "paani kitna peena chahiye",
            "is code mein kya galti hai",
            "cricket team ka captain kaun hai",
            "bangalore ka khana kaisa hai",
            "note kar lo baad mein dekhenge",
            "english seekhne ka tareeka batao",
        ] {
            let fixed = repair(said, &apps);
            if fixed != said {
                changed.push(format!("{said} -> {fixed}"));
            }
        }
        assert!(changed.is_empty(), "{changed:#?}");
    }
}
