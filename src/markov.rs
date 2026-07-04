use once_cell::sync::Lazy;
use rand::seq::SliceRandom;
use rand::Rng;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const START: &str = "\u{2}START\u{2}";
pub const END: &str = "\u{2}END\u{2}";
const STATE_SEP: &str = "\u{241F}";

static MENTION_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"<@!?\d+>|<#\d+>|<@&\d+>|<a?:\w+:\d+>").unwrap());
static URL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"https?://\S+").unwrap());

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct MarkovChain {
    pub order: usize,
    pub chain: HashMap<String, HashMap<String, u32>>,
    #[serde(default)]
    pub chain_1: HashMap<String, HashMap<String, u32>>,
    #[serde(default)]
    pub unigrams: HashMap<String, u32>,
}

impl MarkovChain {
    pub fn new(order: usize) -> Self {
        Self {
            order,
            chain: HashMap::new(),
            chain_1: HashMap::new(),
            unigrams: HashMap::new(),
        }
    }

    fn tokenize(text: &str) -> Vec<String> {
        let no_mentions = MENTION_RE.replace_all(text, "");
        let no_urls = URL_RE.replace_all(&no_mentions, "");
        no_urls.split_whitespace().map(|s| s.to_string()).collect()
    }

    fn join_state(state: &[String]) -> String {
        state.join(STATE_SEP)
    }

    pub fn add_text(&mut self, text: &str) -> bool {
        if crate::filter::contains_hate_speech(text) {
            return false;
        }

        let words = Self::tokenize(text);
        if words.len() < 2 {
            return false;
        }

        let mut state: Vec<String> = vec![START.to_string(); self.order];
        let mut last_word = START.to_string();

        for word in &words {
            let key = Self::join_state(&state);
            *self
                .chain
                .entry(key)
                .or_default()
                .entry(word.clone())
                .or_insert(0) += 1;
            *self
                .chain_1
                .entry(last_word.clone())
                .or_default()
                .entry(word.clone())
                .or_insert(0) += 1;
            *self.unigrams.entry(word.clone()).or_insert(0) += 1;

            last_word = word.clone();
            state.remove(0);
            state.push(word.clone());
        }

        let key = Self::join_state(&state);
        *self
            .chain
            .entry(key)
            .or_default()
            .entry(END.to_string())
            .or_insert(0) += 1;
        *self
            .chain_1
            .entry(last_word)
            .or_default()
            .entry(END.to_string())
            .or_insert(0) += 1;
        true
    }

    pub fn generate(&self, seed_words: Option<&[String]>, max_words: usize) -> Option<String> {
        if self.chain.is_empty() {
            return None;
        }

        let mut state = self
            .pick_start_state(seed_words)
            .unwrap_or_else(|| vec![START.to_string(); self.order]);
        let mut result: Vec<String> = Vec::new();
        let mut rng = rand::thread_rng();
        let mut last_word: Option<String> = None;

        for _ in 0..max_words {
            let key = Self::join_state(&state);

            let next_word = self
                .chain
                .get(&key)
                .filter(|c| !c.is_empty())
                .map(|c| Self::weighted_choice(c, last_word.as_deref(), &mut rng))
                .or_else(|| {
                    let last = state.last().cloned().unwrap_or_else(|| START.to_string());
                    self.chain_1
                        .get(&last)
                        .filter(|c| !c.is_empty())
                        .map(|c| Self::weighted_choice(c, last_word.as_deref(), &mut rng))
                })
                .or_else(|| {
                    if self.unigrams.is_empty() {
                        None
                    } else {
                        Some(Self::weighted_choice(
                            &self.unigrams,
                            last_word.as_deref(),
                            &mut rng,
                        ))
                    }
                });

            let next_word = match next_word {
                Some(w) => w,
                None => break,
            };

            if next_word == END {
                break;
            }

            result.push(next_word.clone());
            last_word = Some(next_word.clone());
            state.remove(0);
            state.push(next_word);
        }

        if result.is_empty() {
            None
        } else {
            Some(Self::finalize_sentence(result))
        }
    }

    fn pick_start_state(&self, seed_words: Option<&[String]>) -> Option<Vec<String>> {
        let fresh_start = vec![START.to_string(); self.order];

        let seed = match seed_words {
            Some(s) if !s.is_empty() => s,
            _ => return Some(fresh_start),
        };

        let seed_lower: Vec<String> = seed.iter().map(|w| w.to_lowercase()).collect();

        let matches: Vec<Vec<String>> = self
            .chain
            .keys()
            .filter_map(|key| {
                let state: Vec<String> = key.split(STATE_SEP).map(|s| s.to_string()).collect();
                let hit = state
                    .iter()
                    .any(|w| w != START && seed_lower.contains(&w.to_lowercase()));
                if hit {
                    Some(state)
                } else {
                    None
                }
            })
            .collect();

        if let Some(m) = matches.choose(&mut rand::thread_rng()) {
            return Some(m.clone());
        }

        Some(fresh_start)
    }

    fn weighted_choice(choices: &HashMap<String, u32>, avoid: Option<&str>, rng: &mut impl Rng) -> String {
        let filtered: Vec<(&String, u32)> = choices
            .iter()
            .filter(|(w, _)| avoid.map_or(true, |a| w.as_str() != a))
            .map(|(w, c)| (w, *c))
            .collect();

        let candidates: Vec<(&String, u32)> = if filtered.is_empty() {
            choices.iter().map(|(w, c)| (w, *c)).collect()
        } else {
            filtered
        };

        let total: u32 = candidates.iter().map(|(_, c)| c).sum();
        let mut pick = rng.gen_range(0..total.max(1));
        for (word, weight) in &candidates {
            if pick < *weight {
                return (*word).clone();
            }
            pick -= weight;
        }
        candidates[0].0.clone()
    }

    fn finalize_sentence(words: Vec<String>) -> String {
        let mut sentence = words.join(" ");

        if let Some(first) = sentence.chars().next() {
            if first.is_alphabetic() {
                let mut chars = sentence.chars();
                let capitalized_first = chars.next().unwrap().to_uppercase().to_string();
                sentence = format!("{capitalized_first}{}", chars.as_str());
            }
        }

        let ends_with_punct = sentence
            .trim_end()
            .chars()
            .last()
            .map(|c| matches!(c, '.' | '!' | '?'))
            .unwrap_or(false);
        if !ends_with_punct {
            sentence.push('.');
        }

        sentence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_and_generates() {
        let mut mc = MarkovChain::new(2);
        assert!(mc.add_text("the quick brown fox jumps over the lazy dog"));
        assert!(mc.add_text("the quick brown fox runs away fast"));
        let out = mc.generate(None, 20);
        assert!(out.is_some());
    }

    #[test]
    fn too_short_is_not_learned() {
        let mut mc = MarkovChain::new(2);
        assert!(!mc.add_text("hi"));
    }

    #[test]
    fn seed_word_steers_generation() {
        let mut mc = MarkovChain::new(2);
        mc.add_text("bananas are a great source of potassium");
        mc.add_text("i really enjoy eating bananas in the morning");
        let seed = vec!["bananas".to_string()];
        let out = mc.generate(Some(&seed), 20).unwrap();
        assert!(!out.is_empty());
    }

    #[test]
    fn empty_chain_returns_none() {
        let mc = MarkovChain::new(2);
        assert!(mc.generate(None, 20).is_none());
    }

    #[test]
    fn backoff_avoids_dead_ends() {
        let mut mc = MarkovChain::new(2);
        mc.add_text("apples taste great in the fall season");
        mc.add_text("oranges are also pretty tasty honestly");
        let out = mc.generate(None, 30);
        assert!(out.is_some());
        let text = out.unwrap();
        assert!(text.chars().next().unwrap().is_uppercase());
        assert!(text.ends_with('.') || text.ends_with('!') || text.ends_with('?'));
    }

    #[test]
    fn hate_speech_is_never_learned() {
        let mut mc = MarkovChain::new(2);
        assert!(!mc.add_text("i hate you dumb f4ggot get out"));
        assert!(mc.chain.is_empty());
    }

    #[test]
    fn general_profanity_is_still_learned() {
        let mut mc = MarkovChain::new(2);
        assert!(mc.add_text("holy shit that was a great game"));
        assert!(!mc.chain.is_empty());
    }
}
