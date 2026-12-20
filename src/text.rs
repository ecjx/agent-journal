//! How the cache and search cut text: index tokens, vocabulary words and trigrams.

fn is_cjk(character: char) -> bool {
    matches!(character as u32,
        0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F)
}

/// Text as the word index sees it: each CJK character stands alone, so any run of them can be found.
pub fn index_text(text: &str) -> String {
    let mut indexed = String::with_capacity(text.len() + text.len() / 2);
    for character in text.chars() {
        if is_cjk(character) {
            indexed.push(' ');
            indexed.push(character);
            indexed.push(' ');
        } else {
            indexed.push(character);
        }
    }
    indexed
}

/// The words typo widening can offer: runs of letters and digits outside CJK, 3 to 32 long.
pub fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric() || is_cjk(character))
        .filter(|word| {
            let length = word.chars().count();
            (3..=32).contains(&length) && !word.chars().all(|character| character.is_ascii_digit())
        })
        .map(str::to_lowercase)
}

pub fn trigrams(word: &str) -> Vec<String> {
    let characters: Vec<char> = word.chars().collect();
    let mut grams: Vec<String> = Vec::new();
    for window in characters.windows(3) {
        let gram: String = window.iter().collect();
        if !grams.contains(&gram) {
            grams.push(gram);
        }
    }
    grams
}

#[cfg(test)]
mod tests {
    use crate::text::{index_text, trigrams, words};

    #[test]
    fn words_skip_cjk_numbers_and_short_runs() {
        let found: Vec<String> = words("Webhook's 2026 数据库 log-limits at d1e2f3a4").collect();
        assert_eq!(found, vec!["webhook", "log", "limits", "d1e2f3a4"]);
    }

    #[test]
    fn index_text_stands_cjk_characters_apart() {
        assert_eq!(index_text("数据库title"), " 数  据  库 title");
    }

    #[test]
    fn trigrams_are_distinct_windows() {
        assert_eq!(trigrams("aaaa"), vec!["aaa"]);
        assert_eq!(trigrams("数据库a"), vec!["数据库", "据库a"]);
        assert!(trigrams("ab").is_empty());
    }
}
