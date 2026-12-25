use std::collections::HashMap;
use std::sync::LazyLock;

use super::text::{Token, fold};

const NUMBER_WORDS: &str = "zero shunya|one ek|two do|three teen|four char chaar|five paanch panch|six chhe chah|seven saat|eight aath|nine nau|ten das|\
eleven gyarah|twelve barah|thirteen terah|fourteen chaudah|fifteen pandrah|sixteen solah|seventeen satrah|eighteen atharah|nineteen unnis|\
twenty bees|ikkis|bais|teis|chaubis|pachis|chabbis|sattais|atthais|unatis|\
thirty tees|ikattis|battis|taintis|chauntis|paintis|chattis|saintis|adtis|untalis|\
forty chalis|iktalis|bayalis|taintalis|chavalis|paintalis|chiyalis|saintalis|adtalis|unchas|\
fifty pachas|ikyavan|bavan|tirpan|chauvan|pachpan|chappan|sattavan|atthavan|unsath|\
sixty|iksath|basath|tirsath|chausath|painsath|chiyasath|sadsath|adsath|unhattar|\
seventy sattar|ikhattar|bahattar|tihattar|chauhattar|pachhattar|chihattar|satahattar|athahattar|unasi|\
eighty assi|ikyasi|bayasi|tirasi|chaurasi|pachasi|chiyasi|sattasi|athasi|navasi|\
ninety nabbe|ikyanve|baanve|tiranve|chauranve|pachanve|chiyanve|sattanve|atthanve|ninyanve";

static WORDS: LazyLock<HashMap<String, i64>> = LazyLock::new(|| {
    let mut map = HashMap::new();
    for (value, names) in (0i64..).zip(NUMBER_WORDS.split('|')) {
        for name in names.split_whitespace() {
            map.entry(fold(name)).or_insert(value);
        }
    }
    map
});

pub(super) fn ascii_digits(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '०'..='९' => char::from_digit(c as u32 - '०' as u32, 10).unwrap_or('0'),
            _ => c.to_ascii_lowercase(),
        })
        .collect()
}

pub(super) fn word_number(raw: &str, key: &str) -> Option<i64> {
    match raw.to_lowercase().as_str() {
        "at" | "साथ" => None,
        "saath" | "sath" | "साठ" => Some(60),
        _ => WORDS.get(key).copied(),
    }
}

pub(super) fn digits(raw: &str) -> Option<f64> {
    let s = ascii_digits(raw).replace(',', "");
    let plain = s.len() <= 12 && s.starts_with(|c: char| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || c == '.');
    plain.then(|| s.parse().ok()).flatten()
}

pub(super) fn numeral(text: &str, t: &Token) -> Option<f64> {
    let raw = &text[t.start..t.end];
    digits(raw).or_else(|| word_number(raw, &t.key).map(|n| n as f64))
}
