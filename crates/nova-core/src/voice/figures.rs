use std::sync::LazyLock;

use regex::{Captures, Regex};

const WORDS: &str = "शून्य एक दो तीन चार पाँच छह सात आठ नौ दस ग्यारह बारह तेरह चौदह पंद्रह सोलह सत्रह अठारह उन्नीस \
बीस इक्कीस बाईस तेईस चौबीस पच्चीस छब्बीस सत्ताईस अट्ठाईस उनतीस तीस इकतीस बत्तीस तैंतीस चौंतीस पैंतीस छत्तीस सैंतीस अड़तीस उनतालीस \
चालीस इकतालीस बयालीस तैंतालीस चौवालीस पैंतालीस छियालीस सैंतालीस अड़तालीस उनचास पचास इक्यावन बावन तिरपन चौवन पचपन छप्पन सत्तावन अट्ठावन उनसठ \
साठ इकसठ बासठ तिरसठ चौंसठ पैंसठ छियासठ सड़सठ अड़सठ उनहत्तर सत्तर इकहत्तर बहत्तर तिहत्तर चौहत्तर पचहत्तर छिहत्तर सतहत्तर अठहत्तर उनासी \
अस्सी इक्यासी बयासी तिरासी चौरासी पचासी छियासी सत्तासी अट्ठासी नवासी नब्बे इक्यानवे बानवे तिरानवे चौरानवे पचानवे छियानवे सत्तानवे अट्ठानवे निन्यानवे";

static SMALL: LazyLock<Vec<&str>> = LazyLock::new(|| WORDS.split_whitespace().collect());

macro_rules! pattern {
    ($name:ident, $text:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($text).expect("static pattern"));
    };
}

pattern!(GROUPED, r"(\d),(\d)");
pattern!(CLOCK, r"\b(\d{1,2}):(\d{2})(?:\s*([AaPp])\.?[Mm]\.?)?(\s*(?:बजे|बज))?");
pattern!(RUPEES, r"(?:₹|\bRs\.?)\s*(\d+(?:\.\d+)?)");
pattern!(DEGREES, r"(-?\d+(?:\.\d+)?)\s*°\s*(?:C\b)?");
pattern!(PERCENT, r"(\d+(?:\.\d+)?)\s*%");
pattern!(UNITS, r"(\d+(?:\.\d+)?)\s*(GB|MB|KB|TB|km|kg|cm)\b");
pattern!(NUMBER, r"(-)?\b(\d+)(?:\.(\d+))?");

pub fn hindi(n: u64) -> String {
    let small = |n: u64| SMALL[n as usize].to_string();
    let with = |head: String, rest: u64| if rest == 0 { head } else { format!("{head} {}", hindi(rest)) };
    match n {
        0..=99 => small(n),
        100..=999 => with(format!("{} सौ", small(n / 100)), n % 100),
        1_000..=99_999 => with(format!("{} हज़ार", small(n / 1_000)), n % 1_000),
        100_000..=9_999_999 => with(format!("{} लाख", small(n / 100_000)), n % 100_000),
        10_000_000..=999_999_999_999 => with(format!("{} करोड़", hindi(n / 10_000_000)), n % 10_000_000),
        _ => digits(&n.to_string()),
    }
}

fn digits(text: &str) -> String {
    text.chars().filter_map(|c| c.to_digit(10)).map(|d| SMALL[d as usize]).collect::<Vec<_>>().join(" ")
}

fn number(minus: bool, whole: &str, part: Option<&str>) -> String {
    let long = whole.len() > 12 || whole.len() > 1 && whole.starts_with('0');
    let whole = if long { digits(whole) } else { whole.parse().map(hindi).unwrap_or_default() };
    let sign = if minus { "माइनस " } else { "" };
    match part {
        Some(part) => format!("{sign}{whole} दशमलव {}", digits(part)),
        None => format!("{sign}{whole}"),
    }
}

fn clock(c: &Captures) -> String {
    let (hour, minute): (u64, u64) = (c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0));
    if hour > 24 || minute > 59 {
        return c[0].to_string();
    }
    let hour12 = if hour > 12 { hour - 12 } else { hour };
    let said = match (minute, c.get(4).is_some()) {
        (0, _) => format!("{} बजे", hindi(hour12)),
        (30, true) if hour12 == 1 => "डेढ़ बजे".into(),
        (30, true) if hour12 == 2 => "ढाई बजे".into(),
        (30, true) => format!("साढ़े {} बजे", hindi(hour12)),
        _ => format!("{} बजकर {} मिनट", hindi(hour12), hindi(minute)),
    };
    match c.get(3).map(|m| m.as_str()) {
        Some("A" | "a") => format!("सुबह {said}"),
        Some(_) if hour12 >= 8 && hour12 != 12 => format!("रात {said}"),
        Some(_) if (4..8).contains(&hour12) => format!("शाम {said}"),
        Some(_) => format!("दोपहर {said}"),
        None => said,
    }
}

pub fn spell_hindi(text: &str) -> String {
    let mut text = text.to_string();
    while GROUPED.is_match(&text) {
        text = GROUPED.replace_all(&text, "$1$2").into_owned();
    }
    let text = CLOCK.replace_all(&text, clock);
    let text = RUPEES.replace_all(&text, "$1 रुपये");
    let text = DEGREES.replace_all(&text, "$1 डिग्री ");
    let text = PERCENT.replace_all(&text, "$1 प्रतिशत");
    let text = UNITS.replace_all(&text, |c: &Captures| {
        let unit = match &c[2] {
            "GB" => "जीबी",
            "MB" => "एमबी",
            "KB" => "केबी",
            "TB" => "टीबी",
            "km" => "किलोमीटर",
            "kg" => "किलो",
            _ => "सेंटीमीटर",
        };
        format!("{} {unit}", &c[1])
    });
    NUMBER.replace_all(&text, |c: &Captures| number(c.get(1).is_some(), &c[2], c.get(3).map(|m| m.as_str()))).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_spelled_in_hindi() {
        assert_eq!(SMALL.len(), 100);
        for (n, said) in [
            (0, "शून्य"),
            (42, "बयालीस"),
            (99, "निन्यानवे"),
            (100, "एक सौ"),
            (2026, "दो हज़ार छब्बीस"),
            (150_000, "एक लाख पचास हज़ार"),
            (1_400_000_000, "एक सौ चालीस करोड़"),
        ] {
            assert_eq!(hindi(n), said);
        }
    }

    #[test]
    fn everyday_figures_are_readable() {
        for (text, said) in [
            ("वॉल्यूम अब 60% है", "वॉल्यूम अब साठ प्रतिशत है"),
            ("अभी 5:30 बजे हैं", "अभी साढ़े पाँच बजे हैं"),
            ("1:30 बजे", "डेढ़ बजे"),
            ("9:05 PM", "रात नौ बजकर पाँच मिनट"),
            ("22.5°C", "बाईस दशमलव पाँच डिग्री "),
            ("₹1,50,000", "एक लाख पचास हज़ार रुपये"),
            ("122 GB खाली", "एक सौ बाईस जीबी खाली"),
            ("-3", "माइनस तीन"),
            ("09876", "शून्य नौ आठ सात छह"),
            ("कोई अंक नहीं", "कोई अंक नहीं"),
        ] {
            assert_eq!(spell_hindi(text), said, "{text}");
        }
    }
}
