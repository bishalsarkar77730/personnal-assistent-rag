use std::collections::HashSet;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::nlu::text::{fold, is_devanagari};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    Hinglish,
    Hindi,
    English,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplyIn {
    #[default]
    Auto,
    Hindi,
    Hinglish,
    English,
}

static CURRENT: AtomicU8 = AtomicU8::new(Lang::Hinglish as u8);

const HINDI: &str = "hai hain hun hoon tha thi the thay hoga hogi honge karo karna karta karti karte kardo karde karke kiya kijiye karenge \
karunga karungi raha rahi rahe rakho rakhna kya kyu kyun kyon kaise kaisa kaisi kahan kaha kahaan kaun kab kitna kitni kitne kaunsa \
mera meri mere mujhe mujhko tera teri tere tum tumhara tumhari aap aapka aapki aapke apna apni apne hum hamara humko main mein ka ki ke ko se \
aur ya nahi nahin mat haan bhi abhi phir fir yaha yahan waha wahan yeh ye woh wo isko usko iska uska iske uske inka unka kuch koi sab bas \
chalao chalu chala bajao bajado bajana gaana gaane gana gane kholo khol kholdo band bandh karwao badhao badha badhado ghatao kam zyada jyada \
dhire dheere tez awaz awaaz roko ruko rok hatao hata dikhao dikha batao bata bataiye sunao suna bolo bol boliye likho likh bhejo bhej dhundo \
dhoondo dhundho dekho dekh dekhna lagao laga lagado dena dedo dijiye lijiye lelo leke jao jaao aao aaj kal parso subah shaam raat din baje bajke \
samay tarikh mausam baarish barish acha accha achha theek thik sahi galat bada chota chhota naya nayi purana purani agla agle pichla pichle wala \
wali wale bhai yaar dost kaam matlab chahiye sakta sakti sakte gaya gayi gaye diya diye liya liye hua hui hue jaldi thoda thodi bahut bohot \
namaste shukriya dhanyavad aise waise jaise kyonki lekin magar agar toh par upar neeche niche andar bahar saath sirf pehle baad gaon ghar paani \
khana ladka ladki log duniya desh rajdhani pradhanmantri itna itni utna sikhao samjhao samjha padho padh sunna milega milta hota hoti hote";

const ENGLISH: &str = "the a an what when where which who whom whose why how is are was were am be been does did doing done can could would should \
will shall may might must please open close play pause stop start turn show tell give find search make write create send increase decrease raise \
lower reduce of for from with without about into and or but not this that these those there here my your our his her their its you we they he she it \
i me him them us in on at by as if than then have has had much many some any all every more most less least very too also just only now today \
tomorrow yesterday time date day weather time's what's it's i'm don't doesn't can't let's say explain help need want know think like previous next \
latest new first last capital country between difference meaning best good morning evening night thanks thank";

const SHARED: &str = "the me to do so hi par us in on am it at bas log main hum tu band din kaha pe ka";

struct Words {
    written: HashSet<&'static str>,
    sounds: HashSet<String>,
}

impl Words {
    fn new(list: &'static str) -> Self {
        let shared: HashSet<&str> = SHARED.split_whitespace().collect();
        let written: HashSet<&str> = list.split_whitespace().filter(|w| !shared.contains(w)).collect();
        let sounds = written.iter().map(|w| fold(w)).filter(|k| k.chars().count() > 2).collect();
        Self { written, sounds }
    }
}

static HINDI_WORDS: LazyLock<Words> = LazyLock::new(|| Words::new(HINDI));
static ENGLISH_WORDS: LazyLock<Words> = LazyLock::new(|| Words::new(ENGLISH));

fn language_of(word: &str) -> Option<Lang> {
    if SHARED.split_whitespace().any(|w| w == word) {
        return None;
    }
    match (HINDI_WORDS.written.contains(word), ENGLISH_WORDS.written.contains(word)) {
        (true, false) => return Some(Lang::Hindi),
        (false, true) => return Some(Lang::English),
        (true, true) => return None,
        _ => {}
    }
    let sound = fold(word);
    match (HINDI_WORDS.sounds.contains(&sound), ENGLISH_WORDS.sounds.contains(&sound)) {
        (true, false) => Some(Lang::Hindi),
        (false, true) => Some(Lang::English),
        _ => None,
    }
}

impl ReplyIn {
    pub fn for_message(self, text: &str) -> Lang {
        match self {
            Self::Hindi => Lang::Hindi,
            Self::Hinglish => Lang::Hinglish,
            Self::English => Lang::English,
            Self::Auto => heard(text).unwrap_or_else(current),
        }
    }
}

pub fn heard(text: &str) -> Option<Lang> {
    if text.chars().any(is_devanagari) {
        return Some(Lang::Hindi);
    }
    let lower = text.to_lowercase();
    let words: Vec<Lang> =
        lower.split(|c: char| !c.is_alphanumeric() && c != '\'').filter_map(|w| language_of(w.trim_matches('\''))).collect();
    let hindi = words.iter().filter(|w| **w == Lang::Hindi).count();
    let english = words.len() - hindi;
    match (hindi, english) {
        (0, 0) => None,
        (h, e) if h * 2 >= e.max(1) => Some(Lang::Hindi),
        _ => Some(Lang::English),
    }
}

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::SeqCst);
}

pub fn current() -> Lang {
    match CURRENT.load(Ordering::SeqCst) {
        1 => Lang::Hindi,
        2 => Lang::English,
        _ => Lang::Hinglish,
    }
}

pub fn pick<'a>(hindi: &'a str, hinglish: &'a str, english: &'a str) -> &'a str {
    match current() {
        Lang::Hindi => hindi,
        Lang::Hinglish => hinglish,
        Lang::English => english,
    }
}

#[macro_export]
macro_rules! tell {
    ($hindi:literal, $hinglish:literal, $english:literal $(, $arg:expr)* $(,)?) => {
        match $crate::lang::current() {
            $crate::lang::Lang::Hindi => format!($hindi $(, $arg)*),
            $crate::lang::Lang::Hinglish => format!($hinglish $(, $arg)*),
            $crate::lang::Lang::English => format!($english $(, $arg)*),
        }
    };
}

impl Lang {
    pub fn rule(self) -> &'static str {
        match self {
            Self::Hindi => {
                "Reply language: the user is speaking Hindi. Reply in simple everyday spoken Hindi written in Devanagari script, the way people in \
India really talk, not bookish Hindi. Keep app names, song names, file names and common English words such as volume, file or screen as people say \
them. Call the user \"सर\" now and then. Do this even if earlier messages, notes or web results are in another language or script."
            }
            Self::Hinglish => {
                "Reply language: reply in natural Hinglish, which is spoken Hindi written in Latin letters, even if earlier messages, notes or web \
results are in another language or script. Call the user Sir now and then."
            }
            Self::English => {
                "Reply language: reply in clear, simple English, even if earlier messages, notes or web results are in another language. Call the \
user Sir now and then."
            }
        }
    }

    pub fn hindi_voice(self) -> bool {
        self != Self::English
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hears_hindi_in_both_scripts_and_english() {
        for text in [
            "आज मौसम कैसा है",
            "volume badhao",
            "Chrome kholo",
            "mujhe ek joke sunao",
            "bhai aaj ka weather kaisa hai",
            "YouTube pe Arijit Singh ka gaana bajao",
            "please notepad band karo",
            "India ki capital kya hai",
            "PC lock karo",
            "awaz thodi kam kar do",
            "woh wali file dhundo",
            "bijli ka bill kaise bharu",
        ] {
            assert_eq!(heard(text), Some(Lang::Hindi), "{text}");
        }
        for text in [
            "what is the capital of India",
            "open Chrome",
            "turn up the volume",
            "play the next song",
            "how do I make tea",
            "tell me a joke",
            "what is the weather in Delhi today",
            "who is the prime minister",
            "who are you",
            "play songs by the best band",
            "how is the main road today",
            "it's too loud, turn it down",
        ] {
            assert_eq!(heard(text), Some(Lang::English), "{text}");
        }
        for text in ["Chrome", "50%", "", "🙂"] {
            assert_eq!(heard(text), None, "{text}");
        }
    }

    #[test]
    fn a_fixed_choice_wins() {
        assert_eq!(ReplyIn::English.for_message("आज मौसम कैसा है"), Lang::English);
        assert_eq!(ReplyIn::Hinglish.for_message("open Chrome"), Lang::Hinglish);
        assert_eq!(ReplyIn::Hindi.for_message("open Chrome"), Lang::Hindi);
        assert_eq!(ReplyIn::Auto.for_message("open Chrome"), Lang::English);
    }
}
