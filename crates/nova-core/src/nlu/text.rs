#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub start: usize,
    pub end: usize,
    pub key: String,
}

pub fn is_devanagari(c: char) -> bool {
    ('\u{0900}'..='\u{097F}').contains(&c)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || is_devanagari(c) && !matches!(c, '।' | '॥')
}

pub fn tokenize(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    for (start, piece) in split_whitespace_spans(text) {
        let lead = piece.len() - piece.trim_start_matches(|c| !is_word_char(c)).len();
        let word = piece[lead..].trim_end_matches(|c| !is_word_char(c));
        if word.is_empty() {
            continue;
        }
        let key = fold(word);
        if !key.is_empty() {
            out.push(Token { start: start + lead, end: start + lead + word.len(), key });
        }
    }
    out
}

fn split_whitespace_spans(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_whitespace().map(move |w| (w.as_ptr() as usize - text.as_ptr() as usize, w))
}

pub fn fold(word: &str) -> String {
    let latin = transliterate(word).to_lowercase();
    let mut chars: Vec<char> = latin.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    chars.push('\0');
    let mut i = 0;
    while i + 1 < chars.len() {
        let (a, b) = (chars[i], chars[i + 1]);
        let (sym, used) = match (a, b) {
            ('p', 'h') => ('f', 2),
            ('c', 'h') => ('c', 2),
            ('s', 'h') => ('s', 2),
            ('c', 'k') => ('k', 2),
            ('e', 'e') => ('i', 2),
            ('o', 'o') => ('u', 2),
            ('x', _) => {
                out.push('k');
                ('s', 1)
            }
            ('w', _) => ('v', 1),
            ('z', _) => ('j', 1),
            ('q' | 'c', _) => ('k', 1),
            ('h', _) if !out.is_empty() => {
                i += 1;
                continue;
            }
            _ => (a, 1),
        };
        if out.last() != Some(&sym) || sym.is_ascii_digit() {
            out.push(sym);
        }
        i += used;
    }
    out.into_iter().collect()
}

pub fn transliterate(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars() {
        if is_devanagari(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

fn flush(run: &mut String, out: &mut String) {
    if !run.is_empty() {
        out.push_str(&devanagari_word(run));
        run.clear();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Consonant(&'static str),
    Vowel(&'static str),
    Schwa,
    Other(char),
}

fn devanagari_word(word: &str) -> String {
    let mut units: Vec<Unit> = Vec::new();
    for c in word.chars() {
        if let Some(k) = consonant(c) {
            units.push(Unit::Consonant(k));
            units.push(Unit::Schwa);
        } else if let Some(v) = matra(c) {
            if units.last() == Some(&Unit::Schwa) {
                units.pop();
            }
            if !v.is_empty() {
                units.push(Unit::Vowel(v));
            }
        } else if let Some(v) = vowel(c) {
            units.push(Unit::Vowel(v));
        } else {
            match c {
                'ं' | 'ँ' => units.push(Unit::Consonant("n")),
                '०'..='९' => {
                    let digit = char::from_digit(c as u32 - '०' as u32, 10).unwrap_or('0');
                    units.push(Unit::Other(digit));
                }
                _ => {}
            }
        }
    }
    if units.len() > 2 && units.last() == Some(&Unit::Schwa) {
        units.pop();
    }
    let voiced = |u: &Unit| matches!(u, Unit::Vowel(_) | Unit::Schwa);
    let mut i = units.len();
    while i > 0 {
        i -= 1;
        if units[i] == Unit::Schwa
            && i >= 2
            && voiced(&units[i - 2])
            && i + 2 < units.len()
            && matches!(units[i + 1], Unit::Consonant(_))
            && voiced(&units[i + 2])
        {
            units.remove(i);
        }
    }
    let mut s = String::new();
    for u in units {
        match u {
            Unit::Consonant(k) | Unit::Vowel(k) => s.push_str(k),
            Unit::Schwa => s.push('a'),
            Unit::Other(c) => s.push(c),
        }
    }
    s
}

fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'क' | '\u{0958}' => "k",
        'ख' | '\u{0959}' => "kh",
        'ग' | '\u{095A}' => "g",
        'घ' => "gh",
        'ङ' | 'ञ' | 'ण' | 'न' => "n",
        'च' => "ch",
        'छ' => "ch",
        'ज' | '\u{095B}' => "j",
        'झ' => "jh",
        'ट' | 'त' => "t",
        'ठ' | 'थ' => "th",
        'ड' | 'द' => "d",
        '\u{095C}' => "r",
        'ढ' | 'ध' | '\u{095D}' => "dh",
        'प' => "p",
        'फ' | '\u{095E}' => "f",
        'ब' => "b",
        'भ' => "bh",
        'म' => "m",
        'य' | '\u{095F}' => "y",
        'र' => "r",
        'ल' | 'ळ' => "l",
        'व' => "v",
        'श' | 'ष' => "sh",
        'स' => "s",
        'ह' => "h",
        _ => return None,
    })
}

fn vowel(c: char) -> Option<&'static str> {
    Some(match c {
        'अ' | 'आ' => "a",
        'इ' | 'ई' => "i",
        'उ' | 'ऊ' => "u",
        'ऋ' => "ri",
        'ए' | 'ऍ' => "e",
        'ऐ' => "ai",
        'ओ' | 'ऑ' => "o",
        'औ' => "au",
        _ => return None,
    })
}

fn matra(c: char) -> Option<&'static str> {
    Some(match c {
        'ा' => "a",
        'ि' | 'ी' => "i",
        'ु' | 'ू' => "u",
        'ृ' => "ri",
        'े' | 'ॅ' => "e",
        'ै' => "ai",
        'ो' | 'ॉ' => "o",
        'ौ' => "au",
        '्' => "",
        _ => return None,
    })
}

pub fn within_distance(a: &str, b: &str, max: usize) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len().abs_diff(b.len()) > max {
        return false;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            row[j + 1] = (prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(row[j] + 1);
        }
        if row.iter().min().is_some_and(|m| *m > max) {
            return false;
        }
        prev = row;
    }
    prev[b.len()] <= max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_share_a_key() {
        for (a, b) in [("आवाज़", "awaaz"), ("खोलो", "kholo"), ("अगला", "agla"), ("गाना", "gaana"), ("बढ़ाओ", "badhao"), ("कुछ", "kuch")]
        {
            assert_eq!(fold(a), fold(b), "{a} vs {b}");
        }
    }

    #[test]
    fn devanagari_digits_and_spans() {
        let text = "  १० मिनट, please!";
        let t = tokenize(text);
        assert_eq!(t[0].key, "10");
        assert_eq!(&text[t[1].start..t[1].end], "मिनट");
        assert_eq!(&text[t[2].start..t[2].end], "please");
    }

    #[test]
    fn repeated_digits_survive_folding() {
        assert_eq!(fold("100"), "100");
        assert_eq!(fold("2200"), "2200");
    }

    #[test]
    fn distance_is_bounded() {
        assert!(within_distance("vatsep", "vatsap", 1));
        assert!(!within_distance("excel", "edge", 1));
    }

    #[test]
    fn odd_input_does_not_panic() {
        for s in ["", "   ", "्", "़़", "ा", "🙂🙂", "...", "\u{0}", "क्", "॥"] {
            tokenize(s);
            fold(s);
        }
    }
}
