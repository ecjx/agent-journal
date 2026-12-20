//! The excerpt shown under each hit.

const SNIPPET_BEFORE: usize = 40;

const SNIPPET_AFTER: usize = 100;

/// A short excerpt of the body around the first term it contains.
pub fn snippet(body: &str, terms: &[String]) -> String {
    let characters: Vec<char> = body.chars().collect();
    let folded: Vec<char> = characters
        .iter()
        .map(|character| fold(*character))
        .collect();
    let position = terms
        .iter()
        .filter_map(|term| {
            let needle: Vec<char> = term.chars().map(fold).collect();
            if needle.is_empty() || needle.len() > folded.len() {
                return None;
            }
            folded
                .windows(needle.len())
                .position(|window| window == needle.as_slice())
        })
        .min();
    let (start, end) = match position {
        Some(at) => (
            at.saturating_sub(SNIPPET_BEFORE),
            (at + SNIPPET_AFTER).min(characters.len()),
        ),
        None => (0, (SNIPPET_BEFORE + SNIPPET_AFTER).min(characters.len())),
    };
    let excerpt: String = characters[start..end].iter().collect();
    let mut text = excerpt.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        text.insert(0, '…');
    }
    if end < characters.len() {
        text.push('…');
    }
    text
}

/// Lowercases one character to one character, so positions in the folded text match the original.
fn fold(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(single), None) => single,
        _ => character,
    }
}

#[cfg(test)]
mod tests {
    use crate::search::snippet::snippet;

    #[test]
    fn snippets_centre_on_the_first_term_and_fold_case() {
        let body = format!(
            "{} The Webhook retries for twelve seconds.\nThen it stops.",
            "x ".repeat(60)
        );
        let text = snippet(&body, &["webhook".to_string()]);
        assert!(text.starts_with('…'), "{text}");
        assert!(
            text.contains("The Webhook retries for twelve seconds. Then it stops."),
            "{text}"
        );
    }
}
