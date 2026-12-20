//! The text `journal add` reads: `key: value` headers, a blank line, then the Markdown body.

use std::collections::HashSet;

use anyhow::{Result, bail};

use crate::entry::{KINDS, normalize_topic};

const KEYS: &str = "agent, model, session, kind, title, topic, commit";

/// An entry as written to `journal add`, before the tool fills in time, place and id.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Draft {
    pub agent: String,
    pub model: Option<String>,
    pub session: Option<String>,
    pub kind: String,
    pub title: String,
    pub topics: Vec<String>,
    pub commits: Vec<String>,
    pub body: String,
}

fn push_unique(values: &mut Vec<String>, value: String) {
    if !values.contains(&value) {
        values.push(value);
    }
}

/// Splits at the first blank line: the headers before it, the body after.
fn split_header(text: &str) -> Option<(&str, &str)> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim().is_empty() {
            return Some((&text[..offset], &text[offset + line.len()..]));
        }
        offset += line.len();
    }
    None
}

/// Parses `key: value` headers, a blank line, then the Markdown body.
pub fn parse(text: &str) -> Result<Draft> {
    let text = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .replace("\r\n", "\n");
    let Some((header, body)) = split_header(&text) else {
        bail!(
            "an entry is `key: value` headers, a blank line, then the body; no blank line followed the headers"
        );
    };
    let mut draft = Draft::default();
    let mut seen = HashSet::new();
    for (number, line) in header.lines().enumerate() {
        let Some((key, value)) = line.split_once(':') else {
            bail!("header line {} is not `key: value`: {line:?}", number + 1);
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim();
        if value.is_empty() {
            bail!("header `{key}` has no value");
        }
        let repeatable = matches!(key.as_str(), "topic" | "commit");
        if !repeatable && !seen.insert(key.clone()) {
            bail!("header `{key}` appears twice");
        }
        match key.as_str() {
            "agent" => draft.agent = value.to_lowercase(),
            "model" => draft.model = Some(value.to_string()),
            "session" => draft.session = Some(value.to_string()),
            "kind" => draft.kind = value.to_lowercase(),
            "title" => draft.title = value.to_string(),
            "topic" => push_unique(&mut draft.topics, normalize_topic(value)),
            "commit" => push_unique(&mut draft.commits, value.to_string()),
            _ => bail!("unknown header `{key}` (known: {KEYS})"),
        }
    }
    if draft.agent.is_empty() {
        bail!("missing header `agent:` (who writes: claude, codex, agy, human)");
    }
    if draft.kind.is_empty() {
        bail!("missing header `kind:` (one of: {})", KINDS.join(", "));
    }
    if !KINDS.contains(&draft.kind.as_str()) {
        bail!("kind `{}` is not one of: {}", draft.kind, KINDS.join(", "));
    }
    if draft.title.is_empty() {
        bail!("missing header `title:`");
    }
    draft.body = body.trim_start_matches('\n').trim_end().to_string();
    if draft.body.is_empty() {
        bail!("the body after the blank line is empty");
    }
    Ok(draft)
}

#[cfg(test)]
mod tests {
    use crate::entry::draft::parse;

    #[test]
    fn parses_headers_and_body() {
        let draft = parse(
            "agent: Claude\nkind: fix\ntitle: Retry limits\ntopic: Payment  Webhooks\ntopic: payment webhooks\ncommit: d1e2f3a4\n\nWhy it changed.\n\n- detail\n",
        )
        .unwrap();
        assert_eq!(draft.agent, "claude");
        assert_eq!(draft.topics, vec!["payment webhooks"]);
        assert_eq!(draft.commits, vec!["d1e2f3a4"]);
        assert_eq!(draft.body, "Why it changed.\n\n- detail");
    }

    #[test]
    fn accepts_windows_line_ends_and_a_byte_order_mark() {
        let draft =
            parse("\u{feff}agent: codex\r\nkind: note\r\ntitle: T\r\n\r\nBody\r\n").unwrap();
        assert_eq!(
            (draft.agent.as_str(), draft.body.as_str()),
            ("codex", "Body")
        );
    }

    #[test]
    fn refuses_what_it_cannot_store() {
        for (text, expected) in [
            ("agent: a\nkind: fix\ntitle: t\nBody", "no blank line"),
            ("agent: a\nkind: fix\n\nBody", "missing header `title:`"),
            ("agent: a\nkind: chore\ntitle: t\n\nBody", "kind `chore`"),
            (
                "agent: a\nkind: fix\ntitle: t\nfiles: x\n\nBody",
                "unknown header `files`",
            ),
            (
                "agent: a\nkind: fix\ntitle: t\ntitle: u\n\nBody",
                "appears twice",
            ),
            (
                "agent: a\nkind: fix\ntitle: t\n\n  \n",
                "body after the blank line is empty",
            ),
            (
                "\nagent: a\nkind: fix\ntitle: t\n\nBody",
                "missing header `agent:`",
            ),
        ] {
            let error = parse(text).unwrap_err().to_string();
            assert!(error.contains(expected), "{text:?}: {error}");
        }
    }
}
