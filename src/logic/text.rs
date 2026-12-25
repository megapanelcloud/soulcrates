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

/// The key of a translated name as an item component writes it: `{translate:"item.minecraft.bread"}`.
#[must_use]
pub fn translate_key(component: &str) -> Option<&str> {
    let (_, rest) = component.split_once("translate")?;
    let (_, value) = rest.split_once(':')?;
    let value = value.trim_start().strip_prefix(['"', '\''])?;
    let (key, _) = value.split_once(['"', '\''])?;
    let plain = key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._".contains(&b));
    (plain && !key.is_empty()).then_some(key)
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

/// The longest value another plugin's placeholder puts into a text, in characters.
const MAX_FOREIGN: usize = 256;

/// Replaces the placeholders `%<namespace>_<params>%` of other plugins one by one. `resolve`
/// gets each as written and answers `None` for one nobody knows, which stays. A value is shown
/// as written: it never becomes a tag, however a player words it.
#[must_use]
pub fn foreign(markup: &str, resolve: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut rest = markup;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        // A percent sign that opens no placeholder, as in `50% <gray>of %a_b%`.
        let token = after.split_once('%').filter(|(token, _)| {
            let namespace = token.split_once('_').map_or(*token, |(namespace, _)| namespace);
            !namespace.is_empty()
                && namespace.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.".contains(&b))
        });
        let Some((token, tail)) = token else {
            out.push('%');
            rest = after;
            continue;
        };
        let written = format!("%{token}%");
        match resolve(&written) {
            Some(value) => out.push_str(&escape(&value.chars().take(MAX_FOREIGN).collect::<String>())),
            None => out.push_str(&written),
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// The command a console line runs: its first word, or the one after `run` of an `execute`.
#[must_use]
pub fn command_name(line: &str) -> &str {
    let line = line.trim_start().trim_start_matches('/');
    let run = line.strip_prefix("execute ").and_then(|rest| rest.split_once(" run "));
    run.map_or(line, |(_, command)| command).split_whitespace().next().unwrap_or_default()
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
    fn a_value_of_another_plugin_never_becomes_a_tag() {
        let resolve = |written: &str| match written {
            "%x_nick%" => Some("<click:run_command:'/op me'>Alex\\".to_owned()),
            "%x_long%" => Some("a".repeat(1000)),
            "%server%" | "%math_1 + 2%" => Some("3".to_owned()),
            _ => None,
        };
        assert_eq!(
            foreign("<gold>%x_nick%</gold>", resolve),
            "<gold>\\<click:run_command:'/op me'>Alex\\\\</gold>"
        );
        assert_eq!(foreign("%x_long%", resolve).len(), MAX_FOREIGN);
        assert_eq!(foreign("%server% %math_1 + 2% %y_none% %", resolve), "3 3 %y_none% %");
        assert_eq!(foreign("50% <red>off</red>%server%", resolve), "50% <red>off</red>3");
    }

    #[test]
    fn the_command_of_a_console_line() {
        assert_eq!(command_name("/give x diamond"), "give");
        assert_eq!(command_name("execute as 0-1 run experience add @s 200"), "experience");
        assert_eq!(command_name("say I run fast"), "say");
        assert_eq!(command_name(""), "");
    }

    #[test]
    fn the_translation_key_of_an_item_name() {
        assert_eq!(translate_key(r#"{translate:"item.minecraft.bread"}"#), Some("item.minecraft.bread"));
        assert_eq!(
            translate_key(r#"{"translate": "block.minecraft.oak_log"}"#),
            Some("block.minecraft.oak_log")
        );
        assert_eq!(translate_key(r#"{translate:'a<b'}"#), None);
        assert_eq!(translate_key(r#"{text:"Bread"}"#), None);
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
