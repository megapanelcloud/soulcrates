//! Small text rules: placeholders, names and ids.

/// Replaces `{key}` for every pair.
#[must_use]
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let found = after.find('}').and_then(|close| {
            let key = &after[..close];
            values.iter().find(|(k, _)| *k == key).map(|(_, v)| (close, *v))
        });
        match found {
            Some((close, value)) => {
                out.push_str(value);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A readable name of an item id: `minecraft:diamond_sword` is `Diamond Sword`.
#[must_use]
pub fn title_case(id: &str) -> String {
    let id = id.rsplit(':').next().unwrap_or(id);
    id.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase()).unwrap_or_default();
            format!("{first}{}", chars.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a crate, prize or location id is safe in file names, data keys and commands.
#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Makes text from players or item names harmless inside `MiniMessage`.
#[must_use]
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('<', "\\<")
}

/// The words of `MiniMessage` markup without its tags, for the console.
#[must_use]
pub fn strip(markup: &str) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut chars = markup.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if matches!(chars.peek(), Some('<' | '\\')) => out.extend(chars.next()),
            '<' => {
                // A quoted argument may hold `>`.
                let mut quote = None;
                for c in chars.by_ref() {
                    match (quote, c) {
                        (None, '>') => break,
                        (None, '\'' | '"') => quote = Some(c),
                        (Some(q), c) if c == q => quote = None,
                        _ => {}
                    }
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// A UUID as commands read it: `069a79f4-44e9-4726-a5be-fca90e38aaf5`.
#[must_use]
pub fn uuid(value: u128) -> String {
    let hex = format!("{value:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    [part(0, 8), part(8, 12), part(12, 16), part(16, 20), part(20, 32)].join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uuid_reads_as_commands_want_it() {
        assert_eq!(uuid(0x069a_79f4_44e9_4726_a5be_fca9_0e38_aaf5), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert_eq!(uuid(1), "00000000-0000-0000-0000-000000000001");
    }

    #[test]
    fn placeholders_are_replaced_once() {
        let out = fill("{a} and {b} and {c} {", &[("a", "{b}"), ("b", "two")]);
        assert_eq!(out, "{b} and two and {c} {");
    }

    #[test]
    fn names_and_ids() {
        assert_eq!(title_case("minecraft:diamond_sword"), "Diamond Sword");
        assert!(is_id("vote-crate_2"));
        assert!(!is_id("Vote Crate"));
        assert!(!is_id(""));
        assert_eq!(escape("<red>x"), "\\<red>x");
        assert_eq!(strip("<red><hover:show_text:'<b>x'>Hi</hover> \\<you>"), "Hi <you>");
    }
}
