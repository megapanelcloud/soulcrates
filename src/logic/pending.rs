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
    /// Whether the win was told and its commands taken: what is left are only stacks that
    /// did not fit yet.
    pub told: bool,
}

/// Version 1 had no `told`; it is still read.
const VERSION: u8 = 2;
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
        out.push(u8::from(self.told));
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
        let version = *r.take(1)?.first()?;
        if version == 0 || version > VERSION {
            return None;
        }
        let crate_id = r.text()?;
        let crate_name = r.text()?;
        let told = version > 1 && r.take(1)?.first() == Some(&1);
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
        r.0.is_empty().then_some(Pending { crate_id, crate_name, won, told })
    }

    /// Takes the next stacks to hand out, at most `most`. What is taken is no longer owed.
    pub fn take_stacks(&mut self, most: usize) -> Vec<Vec<u8>> {
        let mut taken = Vec::new();
        for won in &mut self.won {
            let count = won.items.len().min(most - taken.len());
            taken.extend(won.items.drain(..count));
        }
        taken
    }

    /// Marks the win as told and takes its commands: both happen once.
    pub fn take_commands(&mut self) -> Vec<String> {
        self.told = true;
        self.won.iter_mut().flat_map(|w| w.commands.drain(..)).collect()
    }

    /// The number of stacks still owed.
    #[must_use]
    pub fn stacks(&self) -> usize {
        self.won.iter().map(|w| w.items.len()).sum()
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
            told: false,
        }
    }

    #[test]
    fn a_record_comes_back_as_written() {
        let pending = sample();
        assert_eq!(Pending::decode(&pending.encode()), Some(pending.clone()));
        assert_eq!(pending.stacks(), 2);
    }

    #[test]
    fn a_big_win_is_handed_out_in_parts_and_each_stack_once() {
        let won = |n: u8| Won { items: (0..30).map(|i| vec![n, i]).collect(), ..sample().won.remove(0) };
        let mut owed = Pending { won: vec![won(1), won(2)], ..sample() };
        assert_eq!(owed.take_commands().len(), 2);
        let mut given = owed.take_stacks(36);
        assert_eq!((given.len(), owed.stacks()), (36, 24));
        // What is left survives the player's data, with nothing to tell or run again.
        let mut owed = Pending::decode(&owed.encode()).unwrap();
        assert!(owed.told && owed.take_commands().is_empty());
        assert!(owed.take_stacks(0).is_empty());
        given.extend(owed.take_stacks(36));
        assert_eq!((given.len(), owed.stacks()), (60, 0));
        given.sort();
        given.dedup();
        assert_eq!(given.len(), 60);
    }

    #[test]
    fn a_record_of_the_first_version_is_read() {
        let mut bytes = sample().encode();
        bytes[0] = 1;
        // Version 1 had no `told` byte after the two texts.
        bytes.remove(1 + 4 + "vote".len() + 4 + "<gold>Vote".len());
        assert_eq!(Pending::decode(&bytes), Some(sample()));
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
