//! Our own small HTTP client for the idea-chat wire: `POST /_srv/<fn>` with
//! a JSON array of the non-extractor args in declaration order (the session's
//! `Auth` extractor rides the bearer header, not the body), the kit's error
//! envelope (`{"e":{"<kind>":{"message":…}}}`) decoded into
//! `server::ServerError`, and the typed answer decoded by chat-model's own
//! serde.
//!
//! We speak the routes ourselves because chat-api's transport is `server`
//! 3.0 and never gets linked. The base URL is whatever `server::configure`
//! installed at startup — the same origin the `#[server]` stubs talk to.
//!
//! One open question, documented by the wire study: idea-chat gates calls on
//! an `x-srv-schema` hash of the fn signature we cannot compute client-side
//! (chat-api is not a dependency). We therefore keep it CONFIGURABLE — see
//! [`set_srv_schema`] below, which the app can call once at startup (or
//! Nicho can hand a value to after a live handshake). The header is sent
//! ONLY when a value has been configured; with nothing configured we send
//! no `x-srv-schema` at all, matching the build that treats it as optional.

use net::{Client, Error};
use serde_json::{Value, from_value, to_value};

use server::{ServerError, base_url};

use super::live;

/// The optional `x-srv-schema` value, set once at startup. Empty means
/// "not configured": no `x-srv-schema` header is sent. Client config, not
/// app state, so it rides the same process-wide holder `auth.rs` uses for
/// the host and token (the kit's stubs read their config the same way).
pub(crate) static SRV_SCHEMA: std::sync::Mutex<String> =
    std::sync::Mutex::new(String::new());

pub(crate) fn set_srv_schema(value: String) {
    *SRV_SCHEMA.lock().unwrap_or_else(move |p| p.into_inner()) = value;
}

fn srv_schema() -> String {
    SRV_SCHEMA.lock().map(move |s| s.clone()).unwrap_or_else(move |p| p.into_inner().clone())
}

/// Seed the schema value from persisted config (the browser's storage on web):
/// Nicho's open question (wire doc §7) is whether a foreign client needs the
/// header and who supplies the hash, so a future settings UI or handshake
/// stores it under this key and the header rides every call. Nothing stores
/// it today, so nothing is sent and the gate stays open.
pub(crate) fn install_srv_schema() {
    let saved = crate::auth::store().get_now("idea_chat.srv_schema").ok().flatten();
    match saved {
        Some(value) => set_srv_schema(value),
        None => {},
    }
}

/// The signed session bearer (`""` on web, where the browser's `session`
/// cookie is the credential and the bearer header is not sent).
fn bearer() -> String {
    crate::auth::current_token()
}

/// The origin `server::configure` installed; an unconfigured client talks to
/// nothing and every call answers a network failure.
pub(crate) fn origin() -> String {
    base_url().unwrap_or_default()
}

/// POST `/_srv/<path>` with the args array, bearer when we hold one, and
/// open the answer: the value inside `{"Ok": …}`, or a refusal decoded from
/// the envelope. Callers that care about the refusal's kind use
/// [`post_envelope`] and read the raw envelope themselves. A refusal that says
/// that the session is over makes the live connection find out whether it is.
pub(crate) async fn post(path: &str, args: Vec<Value>) -> Result<Value, ServerError> {
    let answer = post_envelope(path, args).await.and_then(open_envelope);
    if answer.as_ref().is_err_and(live::is_signed_out) {
        live::ask_again();
    }
    answer
}

/// POST `/_srv/<fn>` and hand back the answer UNOPENED — callers that care
/// about the refusal's kind (`sign_in`'s `Unverified` arms) read the raw
/// envelope, everything else goes through [`post`].
pub(crate) async fn post_envelope(path: &str, args: Vec<Value>) -> Result<Value, ServerError> {
    let client = Client::new()
        .post(origin() + "/_srv/" + &path)
        .header("content-type", "application/json");
    // `header` takes `mut self` by value, so the web arm (session cookie, no
    // bearer header) and the native arm (Authorization: *** each rebind
    // the builder: one move chain, never a use-after-move on `client`.
    // The x-srv-schema gate: sent only when a value was configured (see
    // `set_srv_schema`), since we cannot compute the server's signature hash.
    let schema = srv_schema();
    let client = match schema.is_empty() {
        true => client,
        false => client.header("x-srv-schema", schema),
    };
    let token = bearer();
    let client = match token.is_empty() {
        true => client,
        false => client.header("authorization", "Bearer ".to_owned() + &token),
    };
    let response = match client.json(&args).send().await {
        Ok(response) => response,
        Err(e) => return Err(transport(e)),
    };
    let status = response.status();
    let body = response.text().await.map_err(transport)?;
    read_answer(status, body)
}

/// The envelope of an answer. A call that was turned away before it ran (401
/// without a session, 429 for one too many, 400, 404) has none, only a line of
/// plain text.
fn read_answer(status: u16, body: String) -> Result<Value, ServerError> {
    match serde_json::from_str(&body) {
        Ok(envelope) => Ok(envelope),
        Err(_) if status != 200 => Err(ServerError::Server { status, message: body }),
        Err(e) => Err(ServerError::Codec(format!("deserialize error: {e}"))),
    }
}

/// Open the server's answer. It is `{"Ok": value}` for a success and
/// `{"Err": {"<kind>": {"why", "message", ...}}}` for a refusal, both at HTTP 200;
/// the older `{"e": ...}` envelope and a bare value (a build without the wrapper) are
/// still understood.
pub(crate) fn open_envelope(value: Value) -> Result<Value, ServerError> {
    if let Some(refusal) = value.get("Err") {
        return Err(crate::backend::idea_chat::model::decode_error(serde_json::json!({ "e": refusal })));
    }
    if value.get("e").is_some() {
        return Err(crate::backend::idea_chat::model::decode_error(value));
    }
    Ok(match value {
        Value::Object(mut fields) if fields.contains_key("Ok") => fields.remove("Ok").unwrap_or(Value::Null),
        other => other,
    })
}

#[cfg(test)]
mod envelope_tests {
    use super::{open_envelope, read_answer};
    use serde_json::json;
    use server::ServerError;

    #[test]
    fn a_call_that_was_turned_away_keeps_its_status() {
        assert_eq!(read_answer(200, "{\"Ok\":1}".to_string()).unwrap(), json!({ "Ok": 1 }));
        let turned_away = |status| read_answer(status, "rate limit exceeded; retry in 1s".to_string());
        assert!(matches!(turned_away(429), Err(ServerError::Server { status: 429, .. })));
        assert!(matches!(turned_away(401), Err(ServerError::Server { status: 401, .. })));
        assert!(matches!(turned_away(200), Err(ServerError::Codec(_))));
    }

    #[test]
    fn a_success_is_unwrapped() {
        assert_eq!(open_envelope(json!({ "Ok": { "token": null } })).unwrap(), json!({ "token": null }));
        assert_eq!(open_envelope(json!({ "Ok": "01a1ea8f" })).unwrap(), json!("01a1ea8f"));
        assert_eq!(open_envelope(json!({ "Ok": null })).unwrap(), json!(null));
    }

    #[test]
    fn a_refusal_reads_as_its_message() {
        let refused = open_envelope(json!({ "Err": { "Failed": { "why": "forbidden", "message": "You can't ban them." } } }));
        assert_eq!(crate::errors::friendly(&refused.unwrap_err()), "You can't ban them.".to_string());
    }

    #[test]
    fn a_refusal_without_a_message_reads_as_its_reason() {
        let refused = open_envelope(json!({ "Err": { "Failed": { "why": "bad_credentials" } } }));
        assert_eq!(crate::errors::friendly(&refused.unwrap_err()), "That email and password don't match.".to_string());
    }

    #[test]
    fn the_older_envelope_and_a_bare_value_still_work() {
        let refused = open_envelope(json!({ "e": { "failed": { "message": "nope" } } }));
        assert_eq!(crate::errors::friendly(&refused.unwrap_err()), "nope".to_string());
        assert_eq!(open_envelope(json!({ "id": 1 })).unwrap(), json!({ "id": 1 }));
    }
}

/// Post and decode the answer as a chat-model type — its own serde does the
/// wire shape (UUIDv7 ids arrive as JSON strings).
pub(crate) async fn call_as<T: serde::de::DeserializeOwned>(path: &str, args: Vec<Value>) -> Result<T, ServerError> {
    match post(path, args).await {
        Err(e) => Err(e),
        Ok(value) => match from_value(value) {
            Ok(answer) => Ok(answer),
            Err(e) => Err(ServerError::Codec(e.to_string())),
        },
    }
}

/// A serde-JSON view of any argument.
pub(crate) fn arg<T: serde::Serialize>(value: T) -> Value {
    to_value(value).unwrap_or(Value::Null)
}

/// Fold a `net::Error` into a `ServerError` whose text a user can read.
fn transport(e: Error) -> ServerError {
    match e {
        Error::Timeout => ServerError::Network("the request timed out".to_string()),
        Error::Offline => ServerError::Network("this device is offline".to_string()),
        Error::InvalidUrl(url) => ServerError::Network("invalid url: ".to_owned() + &url),
        Error::Network(why) => ServerError::Network(why),
        Error::Serialize(why) => ServerError::Codec("serialize error: ".to_owned() + &why),
        Error::Deserialize(why) => ServerError::Codec("deserialize error: ".to_owned() + &why),
        Error::Cancelled => ServerError::Cancelled,
        Error::Status { code, body } => ServerError::Server {
            status: code,
            message: body.unwrap_or_else(move || String::new()),
        },
        Error::Other(why) => ServerError::Network(why),
    }
}

/// PUT one upload's bytes to a presigned `Slot::put_url` (the PUT carries
/// the `Content-Type` the slot asked for).
pub(crate) async fn put(url: String, content_type: String, bytes: Vec<u8>) -> Result<(), ServerError> {
    let response = match Client::new()
        .put(url)
        .header("content-type", content_type)
        .body(bytes)
        .send()
        .await
    {
        Ok(response) => response,
        Err(e) => return Err(transport(e)),
    };
    match response.status() {
        200 => Ok(()),
        code => Err(ServerError::Server { status: code, message: "upload rejected".to_string() }),
    }
}

/// Hex-encode open args for the `/_srv/_ws/live?args=` URL convention: the
/// args JSON array, then one hex byte per character.
pub(crate) fn args_hex(args: String) -> String {
    args.as_bytes().iter().map(|b| format!("{:02x}", b)).collect()
}
