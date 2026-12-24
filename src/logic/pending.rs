//! The prizes of an opening that are decided but not yet handed out. It lives in the player's
//! own data next to the inventory, so the key taken and the prize owed are always saved
//! together.

/// One prize owed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Won {
    /// The prize's id in its crate.
    pub prize: String,
    /// Its name as `MiniMessage`.
    pub name: String,
    /// Its rarity's id.
    pub rarity: String,
    /// Whether everybody hears about it.
    pub announce: bool,
    /// The stacks to give, each as item NBT.
    pub items: Vec<Vec<u8>>,
    /// Console commands, with every placeholder filled in.
    pub commands: Vec<String>,
}

/// Everything owed from one opening.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    /// The crate.
    pub crate_id: String,
    /// The crate's name as `MiniMessage`, for messages.
    pub crate_name: String,
    /// The prizes.
    pub won: Vec<Won>,
}

const VERSION: u8 = 1;
/// No list or text is longer; keeps a damaged record from asking for gigabytes.
const MAX: usize = 4 * 1024 * 1024;

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn put_count(out: &mut Vec<u8>, count: usize) {
    out.extend_from_slice(&u32::try_from(count).unwrap_or(0).to_le_bytes());
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }

    fn count(&mut self) -> Option<usize> {
        let bytes = self.take(4)?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(bytes)).ok().filter(|n| *n <= MAX)
    }

    fn bytes(&mut self) -> Option<&'a [u8]> {
        let n = self.count()?;
        self.take(n)
    }

    fn text(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?.to_vec()).ok()
    }

    fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.count()?;
        let mut out = Vec::new();
        for _ in 0..n {
            out.push(read(self)?);
        }
        Some(out)
    }
}

impl Pending {
    /// The record as bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![VERSION];
        put(&mut out, self.crate_id.as_bytes());
        put(&mut out, self.crate_name.as_bytes());
        put_count(&mut out, self.won.len());
        for won in &self.won {
            put(&mut out, won.prize.as_bytes());
            put(&mut out, won.name.as_bytes());
            put(&mut out, won.rarity.as_bytes());
            out.push(u8::from(won.announce));
            put_count(&mut out, won.items.len());
            won.items.iter().for_each(|item| put(&mut out, item));
            put_count(&mut out, won.commands.len());
            won.commands.iter().for_each(|command| put(&mut out, command.as_bytes()));
        }
        out
    }

    /// Reads a record; `None` when it is damaged or from a newer version.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Pending> {
        let mut r = Reader(bytes);
        if r.take(1)?.first() != Some(&VERSION) {
            return None;
        }
        let crate_id = r.text()?;
        let crate_name = r.text()?;
        let won = r.list(|r| {
            Some(Won {
                prize: r.text()?,
                name: r.text()?,
                rarity: r.text()?,
                announce: r.take(1)?.first() == Some(&1),
                items: r.list(|r| r.bytes().map(<[u8]>::to_vec))?,
                commands: r.list(Reader::text)?,
            })
        })?;
        r.0.is_empty().then_some(Pending { crate_id, crate_name, won })
    }

    /// The number of stacks it gives.
    #[must_use]
    pub fn stacks(&self) -> usize {
        self.won.iter().map(|w| w.items.len()).sum()
    }

    /// Whether handing it out runs a command.
    #[must_use]
    pub fn has_commands(&self) -> bool {
        self.won.iter().any(|w| !w.commands.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Pending {
        Pending {
            crate_id: "vote".into(),
            crate_name: "<gold>Vote".into(),
            won: vec![Won {
                prize: "a".into(),
                name: "<red>A".into(),
                rarity: "epic".into(),
                announce: true,
                items: vec![vec![1, 2, 3], vec![]],
                commands: vec!["say hi".into()],
            }],
        }
    }

    #[test]
    fn a_record_comes_back_as_written() {
        let pending = sample();
        assert_eq!(Pending::decode(&pending.encode()), Some(pending.clone()));
        assert_eq!(pending.stacks(), 2);
        assert!(pending.has_commands());
    }

    #[test]
    fn damaged_records_are_refused() {
        let bytes = sample().encode();
        for cut in 0..bytes.len() {
            assert_eq!(Pending::decode(&bytes[..cut]), None, "cut at {cut}");
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(Pending::decode(&longer), None);
        let mut newer = bytes;
        newer[0] = 9;
        assert_eq!(Pending::decode(&newer), None);
    }
}
