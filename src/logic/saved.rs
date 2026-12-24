//! The plugin's numbers inside a player's saved data (NBT), for players who are offline.

use std::collections::HashMap;

/// The compound of the data file that holds plugin data.
const VALUES: &str = "BukkitValues";
/// The prefix of this plugin's keys in it.
const PREFIX: &str = "soulcrates:";

/// A reader over uncompressed NBT that only follows what it needs.
struct Nbt<'a>(&'a [u8]);

impl<'a> Nbt<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (head, tail) = self.0.split_at_checked(n).ok_or("the saved data ends early")?;
        self.0 = tail;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?.first().copied().unwrap_or(0))
    }

    fn integer(&mut self, bytes: usize) -> Result<i64, String> {
        let raw = self.take(bytes)?;
        let sign = if raw.first().is_some_and(|b| b & 0x80 != 0) { -1 } else { 0 };
        Ok(raw.iter().fold(sign, |value: i64, b| (value << 8) | i64::from(*b)))
    }

    fn length(&mut self, bytes: usize) -> Result<usize, String> {
        usize::try_from(self.integer(bytes)?).map_err(|_| "a negative length".to_owned())
    }

    fn name(&mut self) -> Result<&'a [u8], String> {
        let length = self.integer(2)?;
        // Names are unsigned: the sign extension of a long name is undone.
        let length = usize::try_from(length & 0xffff).map_err(|e| e.to_string())?;
        self.take(length)
    }

    /// Skips the payload of a tag.
    fn skip(&mut self, tag: u8, depth: u32) -> Result<(), String> {
        if depth > 64 {
            return Err("the saved data is nested too deeply".to_owned());
        }
        let fixed = match tag {
            1 => 1,
            2 => 2,
            3 | 5 => 4,
            4 | 6 => 8,
            7 => self.length(4)?,
            8 => usize::try_from(self.integer(2)? & 0xffff).map_err(|e| e.to_string())?,
            11 => self.length(4)?.saturating_mul(4),
            12 => self.length(4)?.saturating_mul(8),
            9 => {
                let element = self.byte()?;
                for _ in 0..self.length(4)? {
                    self.skip(element, depth + 1)?;
                }
                0
            }
            10 => {
                while let Some((tag, _)) = self.entry()? {
                    self.skip(tag, depth + 1)?;
                }
                0
            }
            _ => return Err(format!("an unknown tag {tag}")),
        };
        self.take(fixed).map(drop)
    }

    /// The next entry of a compound, `None` at its end.
    fn entry(&mut self) -> Result<Option<(u8, &'a [u8])>, String> {
        match self.byte()? {
            0 => Ok(None),
            tag => Ok(Some((tag, self.name()?))),
        }
    }
}

/// The plugin's whole numbers in a saved player file, by key without the namespace.
pub fn numbers(bytes: &[u8]) -> Result<HashMap<String, i64>, String> {
    let mut nbt = Nbt(bytes);
    if nbt.byte()? != 10 {
        return Err("the saved data has no root compound".to_owned());
    }
    nbt.name()?;
    let mut found = HashMap::new();
    while let Some((tag, name)) = nbt.entry()? {
        if tag != 10 || name != VALUES.as_bytes() {
            nbt.skip(tag, 0)?;
            continue;
        }
        while let Some((tag, name)) = nbt.entry()? {
            let key = std::str::from_utf8(name).ok().and_then(|n| n.strip_prefix(PREFIX));
            let width = match tag {
                1 => Some(1),
                2 => Some(2),
                3 => Some(4),
                4 => Some(8),
                _ => None,
            };
            match (key, width) {
                (Some(key), Some(width)) => {
                    found.insert(key.to_owned(), nbt.integer(width)?);
                }
                _ => nbt.skip(tag, 1)?,
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(out: &mut Vec<u8>, tag: u8, name: &str) {
        out.push(tag);
        out.extend(u16::try_from(name.len()).unwrap().to_be_bytes());
        out.extend(name.as_bytes());
    }

    #[test]
    fn only_the_plugins_numbers_are_read() {
        let mut data = Vec::new();
        named(&mut data, 10, "");
        named(&mut data, 9, "Pos");
        data.extend([6, 0, 0, 0, 1]);
        data.extend(1.5f64.to_be_bytes());
        named(&mut data, 8, "name");
        data.extend([0, 1, b'x']);
        named(&mut data, 10, "BukkitValues");
        named(&mut data, 4, "soulcrates:keys_vote");
        data.extend(12i64.to_be_bytes());
        named(&mut data, 7, "soulcrates:pending");
        data.extend([0, 0, 0, 2, 1, 2]);
        named(&mut data, 3, "other:keys_vote");
        data.extend(9i32.to_be_bytes());
        named(&mut data, 3, "soulcrates:seen");
        data.extend((-2i32).to_be_bytes());
        data.extend([0, 0]);
        let read = numbers(&data).unwrap();
        assert_eq!(read, HashMap::from([("keys_vote".to_owned(), 12), ("seen".to_owned(), -2)]));
        assert!(numbers(&data[..data.len() - 3]).is_err());
        assert!(numbers(&[1, 2]).is_err());
    }
}
