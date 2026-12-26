use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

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

const ENGLISH_SMALL_WORDS: &str = "हाउ=how हाऊ=how व्हाट=what वाट=what वॉट=what व्हाट्स=what's वॉट्स=what's व्हेन=when वेन=when व्हेयर=where वेयर=where व्हिच=which विच=which व्हाई=why वाई=why हू=who हूज=whose \
इज=is आर=are वाज=was द=the दि=the एन=an डू=do डज=does दोएस=does डस=does डिड=did कैन=can कुड=could वुड=would शुड=should विल=will माय=my योर=your यू=you वी=we दे=they \
इट=it इट्स=it's दिस=this दैट=that देयर=there ऑफ=of फ्रॉम=from विद=with विथ=with अबाउट=about एंड=and बट=but हैव=have हैज=has मी=me फॉर=for टू=to";

const ENGLISH_ORDERS: &str = "ओपन=open क्लोज=close प्ले=play पॉज=pause स्टॉप=stop स्टार्ट=start टर्न=turn शो=show टेल=tell गिव=give फाइंड=find सर्च=search मेक=make राइट=write क्रिएट=create सेंड=send \
इनक्रीज=increase इंक्रीज=increase डिक्रीज=decrease रेज=raise लोअर=lower रिड्यूस=reduce लॉक=lock टेक=take प्लीज=please सेट=set म्यूट=mute अनम्यूट=unmute रिज्यूम=resume मिनिमाइज=minimize";

const ENGLISH_COMMON: &str = "ए=a इन=in ऑन=on एट=at आई=i अप=up डाउन=down टाइम=time डेट=date डे=day टुडे=today टुमॉरो=tomorrow नाउ=now वॉल्यूम=volume साउंड=sound ब्राइटनेस=brightness स्क्रीन=screen स्क्रीनशॉट=screenshot \
पीसी=PC कंप्यूटर=computer कम्प्यूटर=computer लैपटॉप=laptop म्यूजिक=music सॉन्ग=song सॉन्ग्स=songs सांग=song नेक्स्ट=next प्रीवियस=previous लास्ट=last मच=much मेनी=many बैटरी=battery लेफ्ट=left \
डेस्कटॉप=desktop विंडो=window विंडोज=windows फाइल=file फाइल्स=files फोल्डर=folder डाउनलोड्स=downloads वेदर=weather दिल्ली=Delhi मुंबई=Mumbai इंडिया=India वर्क=work रॉकेट=rocket इंजन=engine \
जोक=joke न्यूज=news लेटेस्ट=latest परसेंट=percent शट=shut रीस्टार्ट=restart स्लीप=sleep ऑल=all ऐप=app कैपिटल=capital प्राइम=prime मिनिस्टर=minister";

const HINDI_LETTERS: &str = "है हैं हूँ हूं हो था थी थे होगा होगी का की के को में से पर पे ने ना नहीं मत और या भी ही तो यह ये वह वो इस उस उन क्या क्यों क्यूं \
कैसे कैसा कैसी कहाँ कहां कौन कब कितना कितनी कितने मैं मेरा मेरी मेरे मुझे तुम आप आपका आपकी हम एक कर करो करें करना करता करती करते कर दो दे दीजिए कीजिए रहा रही रहे \
गया गई गए जा जाओ लगाओ लगा बंद चालू चला चलाओ खोलो खोल बजाओ बजा बताओ बता बताइए दिखाओ दिखा सुनाओ सुना बढ़ाओ बढ़ा घटाओ कम ज्यादा ज़्यादा थोड़ा थोड़ी आज कल अभी सर भाई जी वाला वाली वाले";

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

fn without_dots(text: &str) -> String {
    text.nfd().filter(|c| *c != '\u{93c}').collect()
}

type Spelled = HashMap<String, &'static str>;

fn spelled(list: &'static str) -> Spelled {
    list.split_whitespace().filter_map(|pair| pair.split_once('=')).map(|(hindi, english)| (without_dots(hindi), english)).collect()
}

static SMALL: LazyLock<Spelled> = LazyLock::new(|| spelled(ENGLISH_SMALL_WORDS));
static ORDERS: LazyLock<Spelled> = LazyLock::new(|| spelled(ENGLISH_ORDERS));
static COMMON: LazyLock<Spelled> = LazyLock::new(|| spelled(ENGLISH_COMMON));
static HINDI_SMALL: LazyLock<HashSet<String>> = LazyLock::new(|| HINDI_LETTERS.split_whitespace().map(without_dots).collect());

fn between_words(c: char) -> bool {
    c.is_whitespace() || c == '।' || c.is_ascii_punctuation()
}

fn english_in_hindi_letters(text: &str) -> bool {
    let plain = without_dots(text);
    let words: Vec<&str> = plain.split(between_words).filter(|w| !w.is_empty() && !matches!(*w, "नोवा" | "हे" | "Nova")).collect();
    let orders = words.first().is_some_and(|w| ORDERS.contains_key(*w));
    let small = words.iter().filter(|w| SMALL.contains_key(**w)).count();
    (orders || small > 0 && small * 4 >= words.len()) && !words.iter().any(|w| HINDI_SMALL.contains(*w))
}

pub fn in_english_letters(text: &str) -> Option<String> {
    if !text.chars().any(is_devanagari) || !english_in_hindi_letters(text) {
        return None;
    }
    let plain = without_dots(text);
    Some(
        plain
            .split_inclusive(between_words)
            .map(|piece| {
                let word = piece.trim_end_matches(between_words);
                let english = [&*SMALL, &*ORDERS, &*COMMON].iter().find_map(|list| list.get(word).copied());
                format!("{}{}", english.unwrap_or(word), &piece[word.len()..])
            })
            .collect(),
    )
}

pub fn heard(text: &str) -> Option<Lang> {
    if text.chars().any(is_devanagari) {
        return Some(if english_in_hindi_letters(text) { Lang::English } else { Lang::Hindi });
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
    fn hears_english_written_in_hindi_letters() {
        for text in [
            "हाउ दोएस ए रॉकेट इंजन वर्क",
            "नोवा, व्हाट इज द टाइम",
            "ओपन क्रोम",
            "व्हाट इज द वेदर इन दिल्ली टुडे",
            "टर्न अप द वॉल्यूम",
            "हू इज द प्राइम मिनिस्टर ऑफ इंडिया",
        ] {
            assert_eq!(heard(text), Some(Lang::English), "{text}");
        }
        for text in [
            "क्रोम ओपन करो",
            "ओपन करो क्रोम",
            "वॉल्यूम बढ़ाओ",
            "नोवा, आज कौन सा दिन है",
            "प्ले स्टोर खोलो",
            "रॉकेट कैसे उड़ता है",
            "दिल्ली का मौसम",
            "स्क्रीनशॉट लो",
            "क्रोम",
        ] {
            assert_eq!(heard(text), Some(Lang::Hindi), "{text}");
        }
    }

    #[test]
    fn english_is_put_back_in_english_letters() {
        assert_eq!(in_english_letters("हाउ दोएस ए रॉकेट इंजन वर्क").as_deref(), Some("how does a rocket engine work"));
        assert_eq!(in_english_letters("ओपन क्रोम।").as_deref(), Some("open क्रोम।"));
        assert_eq!(in_english_letters("क्रोम खोलो"), None);
        assert_eq!(in_english_letters("open Chrome"), None);
    }

    #[test]
    fn a_fixed_choice_wins() {
        assert_eq!(ReplyIn::English.for_message("आज मौसम कैसा है"), Lang::English);
        assert_eq!(ReplyIn::Hinglish.for_message("open Chrome"), Lang::Hinglish);
        assert_eq!(ReplyIn::Hindi.for_message("open Chrome"), Lang::Hindi);
        assert_eq!(ReplyIn::Auto.for_message("open Chrome"), Lang::English);
    }
}
