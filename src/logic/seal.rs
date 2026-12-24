//! The secret in every key item. Item data alone is no proof: a player in creative mode can
//! give themselves any data. Each crate has its own random value, made once per server, so
//! that keys cannot be made up by somebody who has never held one of that crate.

use std::collections::BTreeMap;
use std::collections::hash_map::RandomState;
use std::fmt::Write as _;
use std::hash::{BuildHasher, Hasher};

/// The secret of each crate.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seals {
    known: BTreeMap<String, String>,
    /// A line of the file could not be read. It may hold a secret, so no new one is made:
    /// saving it would rewrite the file and lose that line for good.
    damaged: bool,
}

/// What [`Seals::issue`] found for a crate.
#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    /// The crate has this secret.
    Known(String),
    /// This secret was just made; the file has to be saved.
    Made(String),
    /// The crate has no readable secret and the file must not be rewritten.
    Refused,
}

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

impl Seals {
    /// Whether a key item of a crate carries its secret.
    #[must_use]
    pub fn genuine(&self, crate_id: &str, presented: &str) -> bool {
        self.known.get(crate_id).is_some_and(|secret| secret == presented)
    }

    /// The secret for new key items of a crate.
    pub fn issue(&mut self, crate_id: &str) -> Issue {
        if let Some(secret) = self.known.get(crate_id) {
            return Issue::Known(secret.clone());
        }
        if self.damaged {
            return Issue::Refused;
        }
        let secret = fresh();
        self.known.insert(crate_id.to_owned(), secret.clone());
        Issue::Made(secret)
    }

    /// The file's content.
    #[must_use]
    pub fn write(&self) -> String {
        let mut out = String::new();
        for (crate_id, secret) in &self.known {
            let _ = writeln!(out, "{crate_id} {secret}");
        }
        out
    }

    /// Reads the file. Problems never repeat a line: it may hold a secret.
    #[must_use]
    pub fn read(text: &str) -> (Seals, Vec<String>) {
        let mut seals = Seals::default();
        let mut problems = Vec::new();
        for (number, line) in (1..).zip(text.lines()).filter(|(_, l)| !l.trim().is_empty()) {
            match line.split_whitespace().collect::<Vec<_>>()[..] {
                [crate_id, secret] => {
                    seals.known.insert(crate_id.to_owned(), secret.to_owned());
                }
                _ => {
                    seals.damaged = true;
                    problems.push(format!(
                        "line {number} of key-secrets.txt cannot be read: the file is left as it is \
                         and crates without a readable secret give virtual keys until it is repaired"
                    ));
                }
            }
        }
        (seals, problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(seals: &mut Seals, crate_id: &str) -> String {
        let Issue::Made(secret) = seals.issue(crate_id) else {
            panic!("no new secret for {crate_id}");
        };
        secret
    }

    #[test]
    fn only_the_secret_of_that_crate_makes_a_key() {
        let mut seals = Seals::default();
        let vote = made(&mut seals, "vote");
        let starter = made(&mut seals, "starter");
        assert!(seals.genuine("vote", &vote));
        assert!(!seals.genuine("vote", &starter));
        assert!(!seals.genuine("vote", ""));
        assert!(!seals.genuine("quick", ""));
        assert_eq!(seals.issue("vote"), Issue::Known(vote));
    }

    #[test]
    fn secrets_differ_and_survive_the_file() {
        let (one, two) = (fresh(), fresh());
        assert_ne!(one, two);
        assert_eq!(one.len(), 32);
        let mut seals = Seals::default();
        made(&mut seals, "vote");
        assert_eq!(Seals::read(&seals.write()), (seals, Vec::new()));
    }

    #[test]
    fn a_damaged_file_is_never_rewritten() {
        let (mut seals, problems) = Seals::read("starter abc\nvote secret extra\n");
        assert_eq!(problems.len(), 1);
        assert!(!problems[0].contains("secret extra"));
        assert_eq!(seals.issue("vote"), Issue::Refused);
        assert_eq!(seals.issue("quick"), Issue::Refused);
        assert_eq!(seals.issue("starter"), Issue::Known("abc".to_owned()));
    }
}
