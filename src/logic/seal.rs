//! The secret in every key item. Item data alone is no proof: a player in creative mode can
//! give themselves any data. Each crate has its own random value, made once per server, so
//! that keys cannot be made up by somebody who has never held one of that crate.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher};

/// The secret of each crate.
pub type Seals = BTreeMap<String, String>;

/// A new secret of 128 bits. The standard library keys every hasher from the operating
/// system's randomness.
#[must_use]
pub fn fresh() -> String {
    let half = |part: u8| {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u8(part);
        hasher.finish()
    };
    format!("{:016x}{:016x}", half(0), half(1))
}

/// Whether a key item of a crate carries its secret.
#[must_use]
pub fn genuine(seals: &Seals, crate_id: &str, presented: &str) -> bool {
    seals.get(crate_id).is_some_and(|secret| secret == presented)
}

/// The file's content.
#[must_use]
pub fn write(seals: &Seals) -> String {
    let mut out = String::new();
    for (crate_id, secret) in seals {
        let _ = writeln!(out, "{crate_id} {secret}");
    }
    out
}

/// Reads the file. Problems never repeat a line: it may hold a secret.
#[must_use]
pub fn read(text: &str) -> (Seals, Vec<String>) {
    let mut seals = Seals::new();
    let mut problems = Vec::new();
    for (number, line) in (1..).zip(text.lines()).filter(|(_, l)| !l.trim().is_empty()) {
        match line.split_whitespace().collect::<Vec<_>>()[..] {
            [crate_id, secret] => {
                seals.insert(crate_id.to_owned(), secret.to_owned());
            }
            _ => problems.push(format!("line {number} of the key secrets cannot be read")),
        }
    }
    (seals, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_secret_of_that_crate_makes_a_key() {
        let seals = Seals::from([("vote".to_owned(), fresh()), ("starter".to_owned(), fresh())]);
        assert!(genuine(&seals, "vote", &seals["vote"]));
        assert!(!genuine(&seals, "vote", &seals["starter"]));
        assert!(!genuine(&seals, "vote", ""));
        assert!(!genuine(&seals, "quick", ""));
    }

    #[test]
    fn secrets_differ_and_survive_the_file() {
        let (one, two) = (fresh(), fresh());
        assert_ne!(one, two);
        assert_eq!(one.len(), 32);
        let seals = Seals::from([("vote".to_owned(), one)]);
        assert_eq!(read(&write(&seals)), (seals, Vec::new()));
        let (none, problems) = read("vote secret extra\n");
        assert!(none.is_empty());
        assert!(!problems[0].contains("secret extra"));
    }
}
