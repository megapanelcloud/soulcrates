//! What the plugin holds: the loaded crates and the shared state. Locks are held for a moment,
//! never over a call into the server.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use soulshale_plugin::{FakeEntity, Uuid, World, WorldHandle};

use crate::config::Settings;
use crate::lang::Lang;
use crate::logic::flights::{Flight, Flights};
use crate::logic::ledger::Ledger;
use crate::logic::pending::Won;
use crate::logic::random::Rng;
use crate::logic::seal::{self, Issue, Seals};
use crate::logic::spec::CrateDef;
use crate::logic::spot::{self, Spot, Wins};
use crate::menus::Session;
use crate::storage::{DataFile, Storage};

/// Everything read from the files. Replaced as a whole on reload.
pub struct Catalog {
    /// `config.yml`.
    pub settings: Settings,
    /// The texts.
    pub lang: Lang,
    /// The crates by id.
    pub crates: Vec<Arc<CrateDef>>,
}

impl Catalog {
    /// The crate with an id.
    #[must_use]
    pub fn find(&self, id: &str) -> Option<&Arc<CrateDef>> {
        self.crates.iter().find(|c| c.id.eq_ignore_ascii_case(id))
    }

    /// Reads all files. Broken parts are left out and listed.
    pub fn read(storage: &Storage, problems: &mut Vec<String>) -> Catalog {
        let settings = storage.config().and_then(|text| Settings::read(&text)).unwrap_or_else(|e| {
            problems.push(format!("config.yml: {e}"));
            Settings::default()
        });
        let file = storage.language(&settings.language).unwrap_or_else(|e| {
            problems.push(e);
            None
        });
        let lang = Lang::load(&settings.language, file.as_deref(), problems);
        let mut crates = Vec::new();
        for (id, text) in storage.crates(problems) {
            match CrateDef::read(&id, &text, problems) {
                Ok(def) => crates.push(Arc::new(def)),
                Err(e) => problems.push(format!("crate {id}: {e}")),
            }
        }
        Catalog { settings, lang, crates }
    }
}

/// The server-wide data.
#[derive(Default)]
pub struct Data {
    /// Crate blocks.
    pub spots: Vec<Spot>,
    /// Wins of limited prizes.
    pub wins: Wins,
    /// Keys waiting for offline players.
    pub ledger: Ledger,
    /// The secret of each crate's key items.
    pub seals: Seals,
    /// Ledger numbers applied since the server started.
    pub applied: HashSet<i64>,
    /// Who sent the keys of a ledger entry, for the message to the receiver.
    pub senders: HashMap<i64, String>,
}

/// What placeholders answer from: a copy of an online player's numbers.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    /// Virtual keys by crate.
    pub keys: HashMap<String, i64>,
    /// Openings by crate.
    pub opened: HashMap<String, i64>,
}

/// The shared state.
pub struct Core {
    /// The files.
    pub storage: Storage,
    catalog: Mutex<Arc<Catalog>>,
    data: Mutex<Data>,
    /// Transfers whose receiver does not have the keys yet.
    pub flights: Mutex<Flights<Flight>>,
    /// Prize commands that wait for the player's data to reach the disk.
    pub commands: Mutex<Flights<Vec<Won>>>,
    /// The floating texts above crates.
    pub holograms: Mutex<Vec<Arc<FakeEntity>>>,
    /// When each player last did something that has a pause.
    recent: Mutex<HashMap<(u128, &'static str), Instant>>,
    /// Players with a crafting table open.
    pub tables: Mutex<HashSet<u128>>,
    /// Open menus by player.
    pub sessions: Mutex<HashMap<u128, Session>>,
    /// Placeholder values by player.
    pub stats: Mutex<HashMap<u128, Stats>>,
    rng: Mutex<Rng>,
    serial: AtomicU64,
    /// Tells the menu tokens of this run from those of earlier ones.
    nonce: String,
}

/// Locks, also after a handler failed while holding it: the data stays usable.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number of a player, as map key.
#[must_use]
pub fn id(uuid: Uuid) -> u128 {
    uuid.to_u128()
}

impl Core {
    /// Reads the files.
    pub fn new(storage: Storage, problems: &mut Vec<String>) -> Result<Core, String> {
        let catalog = Catalog::read(&storage, problems);
        let (spots, broken) = spot::read_spots(&storage.load(DataFile::Locations)?);
        problems.extend(broken);
        let wins = spot::read_wins(&storage.load(DataFile::Wins)?);
        let (ledger, broken) = Ledger::read(&storage.load(DataFile::Waiting)?);
        problems.extend(broken);
        let (seals, broken) = Seals::read(&storage.load(DataFile::Seals)?);
        problems.extend(broken);
        Ok(Core {
            storage,
            catalog: Mutex::new(Arc::new(catalog)),
            data: Mutex::new(Data { spots, wins, ledger, seals, ..Data::default() }),
            flights: Mutex::default(),
            commands: Mutex::default(),
            holograms: Mutex::default(),
            recent: Mutex::default(),
            tables: Mutex::default(),
            sessions: Mutex::default(),
            stats: Mutex::default(),
            rng: Mutex::new(Rng::fresh()),
            serial: AtomicU64::new(1),
            nonce: seal::fresh(),
        })
    }

    /// Whether the player did `what` less than `pause` ago; notes this time otherwise.
    pub fn repeated(&self, player: Uuid, what: &'static str, pause: Duration) -> bool {
        let now = Instant::now();
        let mut recent = lock(&self.recent);
        let again = recent.get(&(id(player), what)).is_some_and(|at| now.duration_since(*at) < pause);
        if !again {
            recent.insert((id(player), what), now);
        }
        again
    }

    /// Drops what is remembered about a player who left.
    pub fn forget(&self, player: Uuid) {
        lock(&self.sessions).remove(&id(player));
        lock(&self.tables).remove(&id(player));
        lock(&self.stats).remove(&id(player));
        lock(&self.recent).retain(|(who, _), _| *who != id(player));
    }

    /// The loaded crates.
    #[must_use]
    pub fn catalog(&self) -> Arc<Catalog> {
        Arc::clone(&lock(&self.catalog))
    }

    /// Puts freshly read crates into use.
    pub fn replace(&self, catalog: Catalog) {
        *lock(&self.catalog) = Arc::new(catalog);
    }

    /// The server-wide data. Do not call into the server while holding it.
    pub fn data(&self) -> MutexGuard<'_, Data> {
        lock(&self.data)
    }

    /// Runs with the random generator.
    pub fn random<T>(&self, f: impl FnOnce(&mut Rng) -> T) -> T {
        f(&mut lock(&self.rng))
    }

    /// A number never used before in this run.
    pub fn serial(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::Relaxed)
    }

    /// The mark of one menu session.
    #[must_use]
    pub fn token(&self, serial: u64) -> String {
        format!("{}:{serial}", self.nonce)
    }

    /// The secret the key items of a crate carry; made and saved at its first use. `None` if
    /// none may be made because the file of secrets is damaged.
    #[must_use]
    pub fn seal(&self, crate_id: &str) -> Option<String> {
        let issued = self.data().seals.issue(crate_id);
        match issued {
            Issue::Known(secret) => Some(secret),
            Issue::Made(secret) => {
                self.save(DataFile::Seals);
                soulshale_plugin::info!(
                    "made a new key secret for crate {crate_id}: key items handed out with an earlier one do not work"
                );
                Some(secret)
            }
            Issue::Refused => None,
        }
    }

    /// Saves a data file from the current data.
    pub fn save(&self, file: DataFile) {
        let data = self.data();
        let text = match file {
            DataFile::Locations => spot::write_spots(&data.spots),
            DataFile::Wins => spot::write_wins(&data.wins),
            DataFile::Waiting => data.ledger.write(),
            DataFile::Seals => data.seals.write(),
        };
        // Queued while the data is locked, so that an older content never overtakes a newer.
        self.storage.save(file, text);
    }

    /// The crate at a block. `find` is asked without any lock held.
    #[must_use]
    pub fn spot_at(&self, world: WorldHandle, pos: (i32, i32, i32)) -> Option<Spot> {
        let here: Vec<Spot> = self.data().spots.iter().filter(|s| s.pos == pos).cloned().collect();
        here.into_iter().find(|s| World::find(&s.world).is_ok_and(|w| w == World(world)))
    }
}
