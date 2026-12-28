//! The Uuid <-> i64 table: the bridge between the idea-chat wire's UUIDv7
//! ids (`chat_model::Id`) and the i64s the UI and its persisted state speak.
//!
//! RWND's whole client — its screens, its `ShellState`, its persisted spots
//! like `last_viewed_message` — is keyed by i64s; idea-chat's wire is UUIDv7.
//! The wire study's id plan settles the mapping: first seen, first numbered —
//! the first id to appear on the wire gets 1, the next new one 2, and so on —
//! so a stable order comes from the snapshot's own ordering and never changes
//! once assigned.
//!
//! Ids assigned in one browser session must mean the same thing after a
//! reload — so the table persists in browser storage (the same `platform_storage`
//! store `crate::auth` uses) under a key named per signed-in account: one
//! table per account. The persisted form is the UUIDs in assigned order
//! (position + `FIRST_ID` is the i64), so a reload re-seeds exactly.
//!
//! The table lives in memory once its account is first needed: `see` and
//! `uuid_of` answer from the in-memory table instead of rereading storage and
//! rebuilding on every lookup, so a message row no longer pays for a full load.
//! Storage is read once per account (the first lookup, and again for a newly
//! signed-in account under a different handle), and written through whenever a
//! new id is numbered, exactly as before.
//!
//! The account is an explicit argument on every verb (not a "current account"
//! global): one table per signed-in account, reached with the handle the
//! session was signed in under.

use serde::{Deserialize, Serialize};
use serde_json::from_str as json_from_str;
use serde_json::to_string as json_to_string;

use std::collections::HashMap;

// The i64 ids the table hands out start here: 0 stays reserved (the client
// uses `user_id == 0` as "signed out", and `active_server == 0` etc. as
// "none selected").
pub const FIRST_ID: i64 = 1;

/// The storage key prefix: one table per signed-in account (its handle), so
/// two accounts' id tables never collide — an i64 means one UUID per account.
const KEY_PREFIX: &str = "idea_chat.idmap.";

/// The persisted form: the UUIDs in the order they were assigned. Position
/// plus `FIRST_ID` is the i64 a UUID first got.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Persisted {
    pub uuids: Vec<String>,
}

/// The store this table persists through: the same `platform_storage`
/// namespace `crate::auth` keeps the session in, so one store serves both.
/// Under `cargo test` there is no real platform store, so tests get a shared
/// in-memory one instead (the same store for every test, as one process).
fn store() -> std::sync::Arc<dyn storage::Storage> {
    #[cfg(test)]
    return TEST_STORE
        .get_or_init(|| std::sync::Arc::new(storage::MemoryStorage::new()))
        .clone();
    #[cfg(not(test))]
    crate::auth::store()
}

#[cfg(test)]
static TEST_STORE: std::sync::OnceLock<std::sync::Arc<dyn storage::Storage>> =
    std::sync::OnceLock::new();

fn key(account: String) -> String {
    KEY_PREFIX.to_owned() + &account
}

/// One account's table: the assigned ids in order, and both directions.
#[derive(Clone)]
struct Table {
    order: Vec<String>,
    uuid_to_i: HashMap<String, i64>,
    i_to_uuid: HashMap<i64, String>,
}

impl Table {
    /// A table with no ids assigned.
    fn empty() -> Table {
        Table {
            order: Vec::new(),
            uuid_to_i: HashMap::new(),
            i_to_uuid: HashMap::new(),
        }
    }

    /// Assign `uuid` the next number, or answer the number it already holds.
    /// Persists the table as it stands, so a reload's `load` re-seeds with
    /// exactly these ids.
    fn number(&mut self, account: &str, uuid: &str) -> i64 {
        if let Some(id) = self.uuid_to_i.get(uuid) {
            return *id;
        }
        let id = FIRST_ID + self.order.len() as i64;
        self.order.push(uuid.to_string());
        self.uuid_to_i.insert(uuid.to_string(), id);
        self.i_to_uuid.insert(id, uuid.to_string());
        persist(account, self);
        id
    }

    /// The persisted view of this table.
    fn persisted(&self) -> Persisted {
        Persisted {
            uuids: self.order.clone(),
        }
    }
}

/// Write `table` out under `account`'s key: on web this is localStorage, so
/// ids survive the reload; native keeps the same shape on its own store.
fn persist(account: &str, table: &Table) {
    if account.is_empty() {
        return;
    }
    let payload = table.persisted();
    let encoded = json_to_string(&payload).unwrap_or_default();
    let _ = store().set_now(&key(account.to_string()), &encoded);
}

/// Load `account`'s table straight from storage (a reload's fresh process
/// re-seeds from the persisted list, so the i64s keep meaning the same UUIDs).
fn load(account: &str) -> Table {
    let held = store()
        .get_now(&key(account.to_string()))
        .ok()
        .flatten()
        .unwrap_or_default();
    persisted_table(held)
}

/// A table rebuilt from a persisted list: position plus `FIRST_ID` is the
/// i64 a UUID first got. An absent or unreadable value starts a fresh table.
fn persisted_table(held: String) -> Table {
    let uuids = match json_from_str::<Persisted>(&held) {
        Ok(parsed) => parsed.uuids,
        Err(_) => Vec::new(),
    };
    let mut table = Table::empty();
    for (index, uuid) in uuids.iter().enumerate() {
        table.order.push(uuid.to_string());
        let id = FIRST_ID + index as i64;
        table.uuid_to_i.insert(uuid.to_string(), id);
        table.i_to_uuid.insert(id, uuid.to_string());
    }
    table
}

/// The in-memory tables, one per account, keyed by handle: storage is read
/// only when an account's table is first needed here, so the common path
/// (`see` on every message row, `uuid_of` on every event) is a map hit.
/// A sign-out/sign-in lands on a different handle, which simply loads its own
/// table the same way.
static TABLES: std::sync::LazyLock<std::sync::Mutex<HashMap<String, Table>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(HashMap::new()));

/// The i64 for `uuid` under `account`: first-seen-first-numbered, and a UUID
/// this table has never seen is assigned and persisted here. The map hit is
/// the common path; storage is touched only for a table's first load.
pub(crate) fn see(account: String, uuid: String) -> i64 {
    let mut tables = TABLES.lock().unwrap();
    let table = tables
        .entry(account.to_string())
        .or_insert_with(|| load(&account));
    table.number(&account, &uuid)
}

/// The UUID behind an i64 under `account`, or `None`. The reverse map the
/// event-application path needs.
pub(crate) fn uuid_of(account: String, id: i64) -> Option<String> {
    let mut tables = TABLES.lock().unwrap();
    let table = tables
        .entry(account.to_string())
        .or_insert_with(|| load(&account));
    table.i_to_uuid.get(&id).cloned()
}

/// The account `from` is called `to` now: its table goes along, so every id keeps its meaning.
pub(crate) fn username_changed(from: &str, to: &str) {
    let mut tables = TABLES.lock().unwrap();
    let table = tables.remove(from).unwrap_or_else(|| load(from));
    persist(to, &table);
    tables.insert(to.to_string(), table);
    let _ = store().remove_now(&key(from.to_string()));
}

#[cfg(test)]
/// Drop `account`'s in-memory table so the next lookup re-reads storage — the
/// test's stand for "a reload's fresh process".
fn forget(account: &str) {
    TABLES.lock().unwrap().remove(account);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_uuid_gets_the_same_number() {
        let a = see("acct_same".into(), "uuid-abc".into());
        let b = see("acct_same".into(), "uuid-abc".into());
        assert_eq!(a, b);
        assert_eq!(a, FIRST_ID);
        assert_eq!(uuid_of("acct_same".into(), a).as_deref(), Some("uuid-abc"));
    }

    #[test]
    fn accounts_have_separate_tables() {
        let a = see("acct_one".into(), "uuid-abc".into());
        let b = see("acct_two".into(), "uuid-def".into());
        assert_eq!(a, FIRST_ID);
        assert_eq!(b, FIRST_ID);
        assert_eq!(uuid_of("acct_one".into(), a).as_deref(), Some("uuid-abc"));
        assert_eq!(uuid_of("acct_two".into(), b).as_deref(), Some("uuid-def"));
    }

    #[test]
    fn ids_survive_a_fresh_process() {
        // Start from no in-memory table for this account, so the first lookup
        // is the "fresh process" path: numbers read back from storage.
        TABLES.lock().unwrap().remove("acct_reload");
        let first = see("acct_reload".into(), "uuid-ghi".into());
        assert_eq!(first, FIRST_ID);
        let second = see("acct_reload".into(), "uuid-jkl".into());
        assert_eq!(second, first + 1);
        // Drop the in-memory table again: the numbers must come back the same
        // from what the previous round wrote to storage.
        TABLES.lock().unwrap().remove("acct_reload");
        assert_eq!(see("acct_reload".into(), "uuid-ghi".into()), first);
        assert_eq!(uuid_of("acct_reload".into(), second).as_deref(), Some("uuid-jkl"));
    }

    #[test]
    fn ids_keep_their_meaning_under_a_new_username() {
        let first = see("acct_before".into(), "uuid-mno".into());
        let second = see("acct_before".into(), "uuid-pqr".into());
        username_changed("acct_before", "acct_after");
        assert_eq!(uuid_of("acct_after".into(), first).as_deref(), Some("uuid-mno"));
        assert_eq!(see("acct_after".into(), "uuid-pqr".into()), second);
        // And after a reload.
        TABLES.lock().unwrap().remove("acct_after");
        assert_eq!(uuid_of("acct_after".into(), second).as_deref(), Some("uuid-pqr"));
        // Whoever takes the old name starts anew.
        assert_eq!(uuid_of("acct_before".into(), first), None);
    }

    #[test]
    fn a_table_that_was_not_read_yet_goes_along_too() {
        let id = see("acct_stored".into(), "uuid-stu".into());
        TABLES.lock().unwrap().remove("acct_stored");
        username_changed("acct_stored", "acct_read");
        assert_eq!(uuid_of("acct_read".into(), id).as_deref(), Some("uuid-stu"));
    }
}
