//! The browser's call device: one X25519 key kept in browser storage, with
//! only its public half published to the server through `register_device`.
//! The call verbs work on devices — a join needs a live connection opened
//! under one — so the live socket names this browser's device when the
//! registration lands. The secret never leaves the browser.
//!
//! Each account that signs in here has a key of its own: the server gives a key
//! to the account that publishes it first, and refuses it from any other.
//!
//! The key is made once and persisted (`idea_chat.device_key.<handle>`), so a
//! reload registers the same device again; a corrupt
//! stored value makes a fresh key rather than failing the run. A failed
//! registration (offline, an old server without the verb) leaves the live
//! socket device-less exactly as before, so chat keeps working.

use serde_json::{json, Value};

use chat_keys::DeviceKey;
use chat_model::{Device, Id};

use crate::backend::idea_chat::client;

const KEY_PREFIX: &str = "idea_chat.device_key.";
const DEVICE_NAME: &str = "This browser";

/// The device id this run registered, kept for the live ticket and the call
/// verbs: the server's `Id` (a wire UUIDv7), not the UI's i64.
static DEVICE_ID: std::sync::OnceLock<std::sync::Mutex<Option<Id>>> = std::sync::OnceLock::new();

fn device_id_cell() -> &'static std::sync::Mutex<Option<Id>> {
    DEVICE_ID.get_or_init(Default::default)
}

/// The device id this browser holds for the signed-in account, or `None`
/// while it has none — the live ticket then rides without a device.
pub(crate) fn device_id() -> Option<Id> {
    *device_id_cell().lock().unwrap_or_else(|p| p.into_inner())
}

/// The account has signed out: its device is not the next one's.
pub(crate) fn forget() {
    *device_id_cell().lock().unwrap_or_else(|p| p.into_inner()) = None;
}

/// Where the key of the account with this handle is stored.
fn place(handle: &str) -> String {
    KEY_PREFIX.to_owned() + handle
}

/// The account called `from` is called `to` now, and keeps its key.
pub(crate) fn username_changed(from: &str, to: &str) {
    crate::auth::move_stored(&place(from), &place(to));
}

/// The stored text read back: a corrupt value makes a fresh key from
/// `random` instead of failing the run.
fn key_from_stored(stored: &str, random: [u8; 32]) -> DeviceKey {
    match DeviceKey::from_text(stored) {
        Ok(key) => key,
        Err(_) => DeviceKey::generate(random),
    }
}

/// 32 bytes from the platform's CSPRNG for a new key; zeroes on a failure,
/// which only ever happens when a corrupt value forces a fresh key.
fn random_bytes() -> [u8; 32] {
    let mut random = [0u8; 32];
    let _ = getrandom::getrandom(&mut random);
    random
}

/// `register_device`'s positional args: [name, public].
fn register_args(name: &str, public: &str) -> Vec<Value> {
    vec![json!(name), json!(public)]
}

/// Load or create the key, publish the public half, and keep the answer's
/// id for the run. `None` when the server refuses or is unreachable.
pub(crate) async fn register() -> Option<Id> {
    let store = crate::auth::store();
    let place = place(&crate::auth::current_username());
    let stored = store.get_now(&place).ok().flatten().unwrap_or_default();
    let key = key_from_stored(&stored, random_bytes());
    let public = key.public().as_text();
    let _ = store.set_now(&place, &key.to_text());
    match client::call_as::<Device>("register_device", register_args(DEVICE_NAME, &public)).await {
        Ok(device) => {
            let id = device.id;
            let cell = device_id_cell();
            *cell.lock().unwrap_or_else(|p| p.into_inner()) = Some(id);
            device_id()
        }
        Err(e) => {
            eprintln!("register_device failed: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_text_round_trips_through_from_text() {
        let key = DeviceKey::generate([7u8; 32]);
        let stored = key.to_text();
        let back = DeviceKey::from_text(stored.as_ref());
        match back {
            Ok(restored) => assert_eq!(restored.public().as_text(), key.public().as_text()),
            Err(e) => panic!("the stored key text did not round-trip: {e}"),
        }
    }

    #[test]
    fn the_public_half_is_43_url_safe_characters() {
        let text = DeviceKey::generate([9u8; 32]).public().as_text();
        assert_eq!(text.chars().count(), 43, "the server wants exactly 43 characters");
        assert!(
            text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "the public key is base64url without padding"
        );
    }

    #[test]
    fn a_corrupt_stored_value_makes_a_new_key_without_panicking() {
        let random = [3u8; 32];
        let key = key_from_stored("not base64 at all!", random);
        assert_eq!(key.public().as_text(), DeviceKey::generate(random).public().as_text());
    }

    #[test]
    fn register_device_gets_the_name_and_the_public_half_in_that_order() {
        assert_eq!(
            register_args("This browser", "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
            vec![json!("This browser"), json!("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")]
        );
    }
}
