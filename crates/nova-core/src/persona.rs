use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gender {
    #[default]
    Male,
    Female,
}

static FEMALE: AtomicBool = AtomicBool::new(false);

pub fn set(gender: Gender) {
    FEMALE.store(gender == Gender::Female, Ordering::SeqCst);
}

pub fn current() -> Gender {
    if FEMALE.load(Ordering::SeqCst) { Gender::Female } else { Gender::Male }
}

pub fn me<'a>(male: &'a str, female: &'a str) -> &'a str {
    current().pick(male, female)
}

impl Gender {
    pub fn pick<'a>(self, male: &'a str, female: &'a str) -> &'a str {
        match self {
            Self::Male => male,
            Self::Female => female,
        }
    }

    pub fn rule(self) -> &'static str {
        self.pick(
            "You speak with a man's voice. In Hindi and Hinglish always use masculine forms for yourself \
(karta hoon, kar raha hoon, kar sakta hoon, karunga, करता हूँ, कर रहा हूँ, करूँगा), never feminine ones, even if earlier messages did.",
            "You speak with a woman's voice. In Hindi and Hinglish always use feminine forms for yourself \
(karti hoon, kar rahi hoon, kar sakti hoon, karungi, करती हूँ, कर रही हूँ, करूँगी), never masculine ones, even if earlier messages did.",
        )
    }

    pub fn sample(self) -> &'static str {
        self.pick("नमस्ते सर, मैं नोवा हूँ। अब से मैं इसी आवाज़ में बात करूँगा।", "नमस्ते सर, मैं नोवा हूँ। अब से मैं इसी आवाज़ में बात करूँगी।")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_follows_the_voice() {
        assert!(Gender::Male.rule().contains("kar raha hoon") && !Gender::Male.rule().contains("rahi"));
        assert!(Gender::Female.rule().contains("kar rahi hoon") && !Gender::Female.rule().contains("raha hoon"));
        assert_eq!(Gender::default(), Gender::Male);
        assert_eq!(serde_json::to_string(&Gender::Female).unwrap(), "\"female\"");
    }
}
