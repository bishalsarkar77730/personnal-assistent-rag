use crate::nlu::text::{tokenize, within_distance};

const FEWEST: usize = 4;

pub fn echoes(said: &str, heard: &str) -> bool {
    let heard = tokenize(heard);
    if heard.len() < FEWEST {
        return false;
    }
    let mut said: Vec<String> = tokenize(said).into_iter().map(|t| t.key).collect();
    let same = heard
        .iter()
        .filter(|word| {
            let near = |s: &String| within_distance(s, &word.key, word.key.chars().count() / 3);
            said.iter().position(near).map(|at| said.remove(at)).is_some()
        })
        .count();
    same * 4 >= heard.len() * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "रॉकेट न्यूटन के तीसरे नियम पर काम करता है, जिसके मुताबिक हर क्रिया की बराबर और विपरीत प्रतिक्रिया होती है।";

    #[test]
    fn nova_knows_its_own_words_in_either_script() {
        assert!(echoes(REPLY, "newton ke teesre niyam par kaam karta hai"));
        assert!(echoes(REPLY, "हर क्रिया की बराबर और विपरीत"));
        assert!(echoes("The battery is at 80 percent and charging, Sir.", "battery is at 80 percent and charging sir"));
    }

    #[test]
    fn people_are_still_heard() {
        assert!(!echoes(REPLY, "ab mujhe jet engine ke baare mein batao"));
        assert!(!echoes(REPLY, "volume kam karo"));
        assert!(!echoes("Sir, Chrome open kar diya.", "Chrome band karo"));
        assert!(!echoes("Which file should I open, Sir?", "open the second one from downloads please"));
        assert!(!echoes("", "aaj mausam kaisa rahega"));
    }
}
