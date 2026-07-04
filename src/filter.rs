use once_cell::sync::Lazy;
use std::collections::HashSet;

// slurs (yikes!)
const RAW_BANNED_TERMS: &[&str] = &[
    "nigger", "nigga", "chink", "gook", "spic", "wetback", "kike", "raghead",
    "towelhead", "beaner", "coon", "porchmonkey", "jap", "faggot", "fag",
    "tranny", "retard", "dyke", "gypsy",
];

static BANNED_TERMS: Lazy<HashSet<String>> =
    Lazy::new(|| RAW_BANNED_TERMS.iter().map(|w| normalize(w)).collect());

fn normalize(input: &str) -> String {
    let mut s = input.to_lowercase();

    const SUBSTITUTIONS: &[(char, &str)] = &[
        ('0', "o"), ('1', "i"), ('3', "e"), ('4', "a"), ('5', "s"),
        ('7', "t"), ('8', "b"), ('@', "a"), ('$', "s"), ('!', "i"),
        ('|', "i"), ('+', "t"),
    ];
    for (from, to) in SUBSTITUTIONS {
        s = s.replace(*from, to);
    }

    let letters_only: String = s.chars().filter(|c| c.is_ascii_alphabetic()).collect();

    let mut collapsed = String::new();
    for c in letters_only.chars() {
        if collapsed.chars().last() != Some(c) {
            collapsed.push(c);
        }
    }
    collapsed
}

pub fn contains_hate_speech(text: &str) -> bool {
    for token in text.split_whitespace() {
        let normalized = normalize(token);
        if !normalized.is_empty() && BANNED_TERMS.contains(&normalized) {
            return true;
        }
    }

    let despaced = normalize(text);
    for term in BANNED_TERMS.iter() {
        if term.len() >= 4 && despaced.contains(term.as_str()) {
            return true;
        }
    }

    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catches_plain_slur() {
        assert!(contains_hate_speech("that guy is a f4ggot lol"));
    }

    #[test]
    fn catches_spaced_out_bypass() {
        assert!(contains_hate_speech("you're a n i g g e r honestly"));
    }

    #[test]
    fn catches_punctuated_bypass() {
        assert!(contains_hate_speech("stop being such a t.r.a.n.n.y"));
    }

    #[test]
    fn catches_stretched_letters() {
        assert!(contains_hate_speech("lmaooo you dumb chinnnk"));
    }

    #[test]
    fn allows_general_profanity() {
        assert!(!contains_hate_speech("holy shit that's a great goal"));
        assert!(!contains_hate_speech("fuck yeah dude that's awesome"));
        assert!(!contains_hate_speech("damn that game was hell honestly"));
    }

    #[test]
    fn allows_normal_conversation() {
        assert!(!contains_hate_speech("does anyone want to play chess later"));
    }
}
