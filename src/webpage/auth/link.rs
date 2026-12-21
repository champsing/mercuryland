//! YouTube channel linking: shared one-time link intents, the binding
//! service, and the `POST /v1/link/start` endpoint that hands out authorize
//! URLs.
//!
//! Both link paths — the Discord `connections` flow and the Google OAuth flow
//! — start here by creating a [`LinkIntent`] bound to a Discord user ID and
//! finish through [`link_channel`], so the web SPA and the Discord `/link`
//! command reuse the exact same service.

use super::{extract_admin_claims, extract_claims};
use crate::{
    audit::{Actor, AuditRecord, Category},
    config::{
        CFG_YOUTUBE_TOKEN, DiscordOAuthConfig, discord_oauth_config, google_oauth_redirect_uri,
    },
    database::{link_cooldown, user::User},
    error::ServerError,
    webpage::{with_transaction_value, with_transaction_value_audited},
};
use actix_web::{HttpRequest, HttpResponse, Responder, post, web};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use rand::RngCore;
use rusqlite::Transaction;
use serde::Deserialize;
use serde_json::json;
use std::{
    fmt::Write as _,
    sync::{LazyLock, RwLock},
};

const LINK_TTL_MINUTES: i64 = 10;
const DISCORD_AUTHORIZE_URL: &str = "https://discord.com/oauth2/authorize";
const GOOGLE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_SCOPE_YOUTUBE_READONLY: &str = "https://www.googleapis.com/auth/youtube.readonly";

/// A pending channel-link attempt: a one-time state bound to the Discord user
/// ID that started it. Expired entries are dropped whenever intents are
/// stored or taken.
#[derive(Debug, Clone)]
pub struct LinkIntent {
    state: String,
    discord_id: u64,
    expires_at: DateTime<Utc>,
}

static INTENTS: LazyLock<RwLock<Vec<LinkIntent>>> = LazyLock::new(|| RwLock::new(Vec::new()));

fn generate_state() -> String {
    let mut bytes = [0_u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Store a fresh intent, dropping any entries that already expired.
fn store_intent(intents: &mut Vec<LinkIntent>, state: String, discord_id: u64, now: DateTime<Utc>) {
    intents.retain(|entry| entry.expires_at > now);
    intents.push(LinkIntent {
        state,
        discord_id,
        expires_at: now + ChronoDuration::minutes(LINK_TTL_MINUTES),
    });
}

/// Consume an intent once. Expired entries are dropped and rejected.
fn take_intent(intents: &mut Vec<LinkIntent>, state: &str, now: DateTime<Utc>) -> Option<u64> {
    intents.retain(|entry| entry.expires_at > now);
    let index = intents.iter().position(|entry| entry.state == state)?;
    Some(intents.remove(index).discord_id)
}

/// Create a one-time link intent bound to `discord_id` and return its state.
pub fn create_link_intent(discord_id: u64) -> String {
    let state = generate_state();
    let mut intents = INTENTS.write().unwrap_or_else(|err| err.into_inner());
    store_intent(&mut intents, state.clone(), discord_id, Utc::now());
    state
}

/// Consume the link intent identified by `state`, returning the Discord user
/// ID it was created for. Expired or already used states return `None`.
pub fn take_link_intent(state: &str, now: DateTime<Utc>) -> Option<u64> {
    let mut intents = INTENTS.write().unwrap_or_else(|err| err.into_inner());
    take_intent(&mut intents, state, now)
}

const LISTENER_TTL_MINUTES: i64 = 10;

/// A pending listener authorization: a one-time state with no bound identity,
/// issued to admins by `POST /v1/auth/google/listener/start` and consumed by
/// `GET /v1/auth/google/callback` to store the listener's refresh token.
#[derive(Debug, Clone)]
pub struct ListenerState {
    state: String,
    expires_at: DateTime<Utc>,
}

static LISTENER_STATES: LazyLock<RwLock<Vec<ListenerState>>> =
    LazyLock::new(|| RwLock::new(Vec::new()));

/// Store a fresh listener state, dropping any entries that already expired.
fn store_listener_state(states: &mut Vec<ListenerState>, state: String, now: DateTime<Utc>) {
    states.retain(|entry| entry.expires_at > now);
    states.push(ListenerState {
        state,
        expires_at: now + ChronoDuration::minutes(LISTENER_TTL_MINUTES),
    });
}

/// Consume a listener state once. Expired entries are dropped and rejected.
fn take_listener_state_entry(
    states: &mut Vec<ListenerState>,
    state: &str,
    now: DateTime<Utc>,
) -> bool {
    states.retain(|entry| entry.expires_at > now);
    let Some(index) = states.iter().position(|entry| entry.state == state) else {
        return false;
    };
    states.remove(index);
    true
}

/// Create a one-time listener authorization state.
pub fn create_listener_state() -> String {
    let state = generate_state();
    let mut states = LISTENER_STATES
        .write()
        .unwrap_or_else(|err| err.into_inner());
    store_listener_state(&mut states, state.clone(), Utc::now());
    state
}

/// Consume the listener state identified by `state`, returning whether it was
/// valid. Expired or already used states return `false`.
pub fn take_listener_state(state: &str, now: DateTime<Utc>) -> bool {
    let mut states = LISTENER_STATES
        .write()
        .unwrap_or_else(|err| err.into_inner());
    take_listener_state_entry(&mut states, state, now)
}

/// Percent-encode a query value; RFC 3986 unreserved characters are kept and
/// spaces become `%20` (not `+`, which some OAuth providers read literally).
fn encode_query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

/// Append percent-encoded query parameters to an authorize URL base.
fn authorize_url(base: &str, params: &[(&str, &str)]) -> String {
    let query = params
        .iter()
        .map(|(key, value)| format!("{}={}", encode_query_value(key), encode_query_value(value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{base}?{query}")
}

/// Build the Discord authorize URL for the link flow.
///
/// Unlike the login flow this asks for the `connections` scope as well, so the
/// callback can read the YouTube channel connected to the user's Discord
/// account. All parameters are percent-encoded.
pub fn discord_link_authorize_url(config: &DiscordOAuthConfig, state: &str) -> String {
    authorize_url(
        DISCORD_AUTHORIZE_URL,
        &[
            ("response_type", "code"),
            ("client_id", &config.client_id),
            ("scope", "identify connections"),
            ("state", state),
            ("redirect_uri", &config.redirect_uri),
        ],
    )
}

/// Build the Google authorize URL for the link flow (read-only YouTube scope).
pub fn google_link_authorize_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    authorize_url(
        GOOGLE_AUTHORIZE_URL,
        &[
            ("response_type", "code"),
            ("client_id", client_id),
            ("scope", GOOGLE_SCOPE_YOUTUBE_READONLY),
            ("state", state),
            ("redirect_uri", redirect_uri),
            ("access_type", "online"),
            ("prompt", "select_account"),
        ],
    )
}

/// Build the Google authorize URL for the listener authorization flow.
///
/// Unlike the link flow this asks for `access_type=offline` with
/// `prompt=consent`, so Google always issues a refresh token the listener can
/// use without any interactive step.
pub fn google_listener_authorize_url(client_id: &str, redirect_uri: &str, state: &str) -> String {
    authorize_url(
        GOOGLE_AUTHORIZE_URL,
        &[
            ("response_type", "code"),
            ("client_id", client_id),
            ("scope", GOOGLE_SCOPE_YOUTUBE_READONLY),
            ("state", state),
            ("redirect_uri", redirect_uri),
            ("access_type", "offline"),
            ("prompt", "consent"),
        ],
    )
}

/// Read the Google OAuth client credentials from `YOUTUBE_TOKEN`.
///
/// The environment variable is checked for presence first so a missing
/// configuration surfaces as `Err` (rendered as 503 by the callers) instead of
/// the `CFG_YOUTUBE_TOKEN` panic.
pub fn google_client_credentials() -> Result<(String, String), String> {
    if std::env::var("YOUTUBE_TOKEN")
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        return Err("YOUTUBE_TOKEN environment variable not set".to_string());
    }

    let secret = &*CFG_YOUTUBE_TOKEN;
    if secret.client_id.trim().is_empty() || secret.client_secret.trim().is_empty() {
        return Err("YOUTUBE_TOKEN is missing client_id or client_secret".to_string());
    }
    Ok((secret.client_id.clone(), secret.client_secret.clone()))
}

/// Create a link intent for `discord_id` and return the Discord authorize URL
/// that completes it. `Err` when the Discord OAuth settings are missing.
pub fn start_discord_link(discord_id: u64) -> Result<String, String> {
    let config = discord_oauth_config()?;
    let state = create_link_intent(discord_id);
    Ok(discord_link_authorize_url(&config, &state))
}

/// Create a link intent for `discord_id` and return the Google authorize URL
/// that completes it. `Err` when the Google OAuth settings are missing.
pub fn start_google_link(discord_id: u64) -> Result<String, String> {
    let redirect_uri = google_oauth_redirect_uri()?;
    let (client_id, _) = google_client_credentials()?;
    let state = create_link_intent(discord_id);
    Ok(google_link_authorize_url(&client_id, &redirect_uri, &state))
}

/// Create a listener state and return the Google authorize URL that grants the
/// listener offline access. `Err` when the Google OAuth settings are missing.
pub fn start_google_listener() -> Result<String, String> {
    let redirect_uri = google_oauth_redirect_uri()?;
    let (client_id, _) = google_client_credentials()?;
    let state = create_listener_state();
    Ok(google_listener_authorize_url(
        &client_id,
        &redirect_uri,
        &state,
    ))
}

/// 302-redirect to `location`, used by the OAuth callbacks.
pub(super) fn redirect_response(location: &str) -> Result<HttpResponse, ServerError> {
    let header = actix_web::http::header::HeaderValue::from_str(location)
        .map_err(|err| ServerError::Internal(format!("invalid redirect URL: {err}")))?;
    Ok(HttpResponse::Found()
        .insert_header((actix_web::http::header::LOCATION, header))
        .finish())
}

/// 302-redirect to the frontend `/link/result` page with `status` plus extra
/// query parameters (all percent-encoded).
pub(super) fn link_result_redirect(
    web_origin: &str,
    status: &str,
    extra: &[(&str, &str)],
) -> Result<HttpResponse, ServerError> {
    let mut pairs = vec![("status", status)];
    pairs.extend_from_slice(extra);
    let query = pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode_query_value(key), encode_query_value(value)))
        .collect::<Vec<_>>()
        .join("&");
    let location = format!("{}/link/result?{query}", web_origin.trim_end_matches('/'));
    redirect_response(&location)
}

/// The transactional core of [`link_channel`]: resolve the channel row (or
/// insert a new one), set the Discord binding and — when provided — the channel
/// thumbnail, then record the binding cooldown. Returns the `user.link` audit
/// record for the caller to emit only after the transaction commits.
///
/// The server-side cooldown lets each Discord account bind at most once per
/// [`link_cooldown::LINK_COOLDOWN`] (unlinking does not reset it): when a
/// binding happened too recently, `Err(ServerError::Conflict("link_cooldown"))`
/// is returned before anything is written or audited.
fn bind_user(
    transaction: &Transaction,
    discord_id: u64,
    channel_id: &str,
    display: Option<&str>,
    thumbnail: Option<&str>,
    source: &'static str,
    now: DateTime<Utc>,
) -> Result<AuditRecord, ServerError> {
    let cooling = link_cooldown::last_linked_at(discord_id, transaction)?
        .and_then(|last| link_cooldown::cooldown_remaining(last, now));
    if cooling.is_some() {
        return Err(ServerError::Conflict("link_cooldown".into()));
    }

    let record = match User::by_youtube(channel_id.to_string(), transaction)? {
        Some(mut user) => {
            let before = user.clone();
            user.discord = Some(discord_id);
            user.updated_at = now;
            // 頭像：只有綁定流程拿到值時才覆寫，不把已儲存的網址清成 None。
            if let Some(url) = thumbnail {
                user.youtube_thumbnail = Some(url.to_string());
            }
            user.update(transaction)?;
            AuditRecord::new(Category::User, Actor::discord(discord_id), "user.link")
                .target("user", user.id)
                .before(&before)
                .after(&user)
                .source(source)
        }
        None => {
            let mut user = User {
                id: 0,
                youtube: channel_id.to_string(),
                discord: Some(discord_id),
                coin: 0,
                display: display.unwrap_or(channel_id).to_string(),
                updated_at: now,
                youtube_thumbnail: thumbnail.map(str::to_string),
                sponsor_seen_at: None,
            };
            user.insert(transaction)?;
            AuditRecord::new(Category::User, Actor::discord(discord_id), "user.link")
                .target("user", user.id)
                .after(&user)
                .source(source)
        }
    };
    link_cooldown::record_linked_at(discord_id, now, transaction)?;
    Ok(record)
}

/// Bind `discord_id` to the YouTube channel `channel_id`.
///
/// An existing user row for the channel gets its `discord` column set; a
/// missing row is inserted with `display` (falling back to the channel ID) and
/// a zero coin balance. Either way a `user.link` audit record is written after
/// the transaction commits, and the binding time is recorded in
/// `link_cooldown`. Both OAuth link paths and the Discord `/link` command share
/// this service, so the cooldown limit holds for all of them.
pub async fn link_channel(
    discord_id: u64,
    channel_id: &str,
    display: Option<&str>,
    thumbnail: Option<&str>,
    source: &'static str,
) -> Result<(), ServerError> {
    let channel_id = channel_id.to_string();
    let display = display.map(str::to_string);
    let thumbnail = thumbnail.map(str::to_string);
    with_transaction_value_audited(move |transaction| {
        let record = bind_user(
            transaction,
            discord_id,
            channel_id.as_str(),
            display.as_deref(),
            thumbnail.as_deref(),
            source,
            Utc::now(),
        )?;
        Ok(((), vec![record]))
    })
    .await
    .map(|_| ())
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum LinkProvider {
    Discord,
    Google,
}

#[derive(Debug, Deserialize)]
struct LinkStartRequest {
    provider: LinkProvider,
}

/// `POST /v1/link/start`: create a link intent for the caller and return the
/// provider's authorize URL. Any logged-in user (not only admins) may call it.
///
/// The binding cooldown is enforced here too (not only at bind time), so the
/// disabled frontend button has a server-side match: a direct POST during the
/// window is rejected with `409 link_cooldown` before any intent is created.
#[post("/v1/link/start")]
pub async fn start_handler(
    req: HttpRequest,
    request: web::Json<LinkStartRequest>,
) -> Result<impl Responder, ServerError> {
    let Some(claims) = extract_claims(&req) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    let discord_id = claims.discord_id;
    let cooling = with_transaction_value(move |transaction| {
        let now = Utc::now();
        let last = link_cooldown::last_linked_at(discord_id, transaction)?;
        Ok(last
            .and_then(|last| link_cooldown::cooldown_remaining(last, now))
            .is_some())
    })
    .await?;

    if cooling {
        return Ok(HttpResponse::Conflict().body("link_cooldown"));
    }

    let url = match request.provider {
        LinkProvider::Discord => start_discord_link(discord_id),
        LinkProvider::Google => start_google_link(discord_id),
    };

    match url {
        Ok(url) => Ok(HttpResponse::Ok().json(json!({ "url": url }))),
        Err(err) => {
            log::error!("Link start unavailable: {err}");
            Ok(HttpResponse::ServiceUnavailable().body("連結功能尚未設定"))
        }
    }
}

/// `POST /v1/auth/google/listener/start`: create a one-time listener state and
/// return the Google authorize URL that grants the YouTube listener offline
/// access. Admin only.
#[post("/v1/auth/google/listener/start")]
pub async fn google_listener_start_handler(
    req: HttpRequest,
) -> Result<impl Responder, ServerError> {
    if extract_admin_claims(&req).is_none() {
        return Ok(HttpResponse::Forbidden().finish());
    }

    match start_google_listener() {
        Ok(url) => Ok(HttpResponse::Ok().json(json!({ "url": url }))),
        Err(err) => {
            log::error!("Google listener authorization unavailable: {err}");
            Ok(HttpResponse::ServiceUnavailable().body("YouTube 監聽器授權功能尚未設定"))
        }
    }
}

/// Clear the Discord binding of the user row bound to `discord_id`: the row's
/// `discord` column becomes `NULL` and `updated_at` is refreshed. Returns the
/// audit record; the caller emits it only after the transaction commits.
///
/// `Err(ServerError::Conflict("not_linked"))` when the account has no bound
/// row: `User::by_discord` only matches rows carrying that binding, so an
/// account that was never linked (or is already unlinked) fails the same way.
/// The binding cooldown is intentionally left untouched, matching the Discord
/// `/unlink` command: unlinking does not reset the 2-hour window.
fn unlink_user(discord_id: u64, transaction: &Transaction<'_>) -> Result<AuditRecord, ServerError> {
    let Some(mut user) = User::by_discord(discord_id.to_string(), transaction)? else {
        return Err(ServerError::Conflict("not_linked".into()));
    };
    let before = user.clone();
    user.discord = None;
    user.updated_at = Utc::now();
    user.update(transaction)?;

    Ok(
        AuditRecord::new(Category::User, Actor::discord(discord_id), "user.unlink")
            .target("user", user.id)
            .before(&before)
            .after(&user)
            .source("web:/profile"),
    )
}

/// `POST /v1/link/unlink`: clear the caller's YouTube channel binding. Any
/// logged-in user (not only admins) may call it. Same semantics as the
/// Discord `/unlink` command, and it does not reset the binding cooldown.
#[post("/v1/link/unlink")]
pub async fn unlink_handler(req: HttpRequest) -> Result<impl Responder, ServerError> {
    let Some(claims) = extract_claims(&req) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    let discord_id = claims.discord_id;
    with_transaction_value_audited(move |transaction| {
        let record = unlink_user(discord_id, transaction)?;
        Ok(((), vec![record]))
    })
    .await?;

    Ok(HttpResponse::Ok().json(json!({ "unlinked": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    #[test]
    fn generated_state_is_32_bytes_of_hex() {
        let first = generate_state();
        let second = generate_state();

        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn store_intent_prunes_expired_entries() {
        let now = Utc::now();
        let mut intents = vec![LinkIntent {
            state: "expired".to_string(),
            discord_id: 1,
            expires_at: now - ChronoDuration::seconds(1),
        }];
        intents.push(LinkIntent {
            state: "alive".to_string(),
            discord_id: 2,
            expires_at: now + ChronoDuration::minutes(5),
        });

        store_intent(&mut intents, "fresh".to_string(), 3, now);

        let states: Vec<&str> = intents.iter().map(|entry| entry.state.as_str()).collect();
        assert_eq!(states, vec!["alive", "fresh"]);
        assert_eq!(intents[1].discord_id, 3);
        assert!(intents[1].expires_at > now + ChronoDuration::minutes(9));
    }

    #[test]
    fn take_intent_is_single_use_and_rejects_expired() {
        let now = Utc::now();
        let mut intents = Vec::new();
        store_intent(&mut intents, "usable".to_string(), 100, now);
        store_intent(&mut intents, "stale".to_string(), 200, now);
        // Force one entry to be expired.
        for entry in &mut intents {
            if entry.state == "stale" {
                entry.expires_at = now - ChronoDuration::seconds(1);
            }
        }

        assert_eq!(take_intent(&mut intents, "usable", now), Some(100));
        assert_eq!(take_intent(&mut intents, "usable", now), None);
        assert_eq!(take_intent(&mut intents, "stale", now), None);
        assert!(intents.is_empty());
    }

    #[test]
    fn link_intent_round_trips_through_global_store() {
        let state = create_link_intent(556_677_888);

        assert_eq!(take_link_intent(&state, Utc::now()), Some(556_677_888));
        assert_eq!(take_link_intent(&state, Utc::now()), None);
    }

    #[test]
    fn store_listener_state_prunes_expired_entries() {
        let now = Utc::now();
        let mut states = vec![ListenerState {
            state: "expired".to_string(),
            expires_at: now - ChronoDuration::seconds(1),
        }];
        states.push(ListenerState {
            state: "alive".to_string(),
            expires_at: now + ChronoDuration::minutes(5),
        });

        store_listener_state(&mut states, "fresh".to_string(), now);

        let names: Vec<&str> = states.iter().map(|entry| entry.state.as_str()).collect();
        assert_eq!(names, vec!["alive", "fresh"]);
        assert!(states[1].expires_at > now + ChronoDuration::minutes(9));
    }

    #[test]
    fn take_listener_state_entry_is_single_use_and_rejects_expired() {
        let now = Utc::now();
        let mut states = Vec::new();
        store_listener_state(&mut states, "usable".to_string(), now);
        store_listener_state(&mut states, "stale".to_string(), now);
        // Force one entry to be expired.
        for entry in &mut states {
            if entry.state == "stale" {
                entry.expires_at = now - ChronoDuration::seconds(1);
            }
        }

        assert!(take_listener_state_entry(&mut states, "usable", now));
        assert!(!take_listener_state_entry(&mut states, "usable", now));
        assert!(!take_listener_state_entry(&mut states, "stale", now));
        assert!(states.is_empty());
    }

    #[test]
    fn listener_state_round_trips_through_global_store() {
        let state = create_listener_state();

        assert!(take_listener_state(&state, Utc::now()));
        assert!(!take_listener_state(&state, Utc::now()));
    }

    #[test]
    fn listener_state_rejects_unknown_values() {
        assert!(!take_listener_state("never-issued", Utc::now()));
    }

    #[test]
    fn discord_link_url_encodes_all_parameters() {
        let config = DiscordOAuthConfig {
            client_id: "1234567890".to_string(),
            client_secret: "super-secret".to_string(),
            redirect_uri: "https://api.example.com/v1/auth/discord/callback".to_string(),
            web_origin: "https://www.example.com".to_string(),
        };
        let url = discord_link_authorize_url(&config, "abc123");
        assert!(url.starts_with("https://discord.com/oauth2/authorize?"));

        let parsed = reqwest::Url::parse(&url).expect("URL should parse");
        let params: std::collections::HashMap<String, String> =
            parsed.query_pairs().into_owned().collect();

        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("code")
        );
        assert_eq!(
            params.get("client_id").map(String::as_str),
            Some("1234567890")
        );
        assert_eq!(
            params.get("scope").map(String::as_str),
            Some("identify connections")
        );
        assert_eq!(params.get("state").map(String::as_str), Some("abc123"));
        assert_eq!(
            params.get("redirect_uri").map(String::as_str),
            Some("https://api.example.com/v1/auth/discord/callback")
        );
        // The scope and redirect URI must be percent-encoded in the raw query.
        assert!(url.contains("scope=identify%20connections"));
        assert!(url.contains("redirect_uri=https%3A%2F%2Fapi.example.com"));
    }

    #[test]
    fn google_link_url_encodes_all_parameters() {
        let url = google_link_authorize_url("google-client", "https://api.example.com/gcb", "xyz");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));

        let parsed = reqwest::Url::parse(&url).expect("URL should parse");
        let params: std::collections::HashMap<String, String> =
            parsed.query_pairs().into_owned().collect();

        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("code")
        );
        assert_eq!(
            params.get("client_id").map(String::as_str),
            Some("google-client")
        );
        assert_eq!(
            params.get("scope").map(String::as_str),
            Some("https://www.googleapis.com/auth/youtube.readonly")
        );
        assert_eq!(params.get("state").map(String::as_str), Some("xyz"));
        assert_eq!(
            params.get("redirect_uri").map(String::as_str),
            Some("https://api.example.com/gcb")
        );
        assert_eq!(
            params.get("access_type").map(String::as_str),
            Some("online")
        );
        assert_eq!(
            params.get("prompt").map(String::as_str),
            Some("select_account")
        );
        // The readonly scope must be percent-encoded in the raw query string.
        assert!(url.contains("scope=https%3A%2F%2Fwww.googleapis.com%2Fauth%2Fyoutube.readonly"));
    }

    #[test]
    fn google_listener_url_asks_for_offline_access() {
        let url =
            google_listener_authorize_url("google-client", "https://api.example.com/gcb", "xyz");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));

        let parsed = reqwest::Url::parse(&url).expect("URL should parse");
        let params: std::collections::HashMap<String, String> =
            parsed.query_pairs().into_owned().collect();

        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("code")
        );
        assert_eq!(
            params.get("scope").map(String::as_str),
            Some("https://www.googleapis.com/auth/youtube.readonly")
        );
        assert_eq!(params.get("state").map(String::as_str), Some("xyz"));
        assert_eq!(
            params.get("access_type").map(String::as_str),
            Some("offline")
        );
        assert_eq!(params.get("prompt").map(String::as_str), Some("consent"));
    }

    #[test]
    fn encode_query_value_keeps_unreserved_and_escapes_the_rest() {
        assert_eq!(
            encode_query_value("UC_x5XG1OV2P6uZZ5FSM9Ttw"),
            "UC_x5XG1OV2P6uZZ5FSM9Ttw"
        );
        assert_eq!(
            encode_query_value("identify connections"),
            "identify%20connections"
        );
        assert_eq!(
            encode_query_value("https://a.example/x"),
            "https%3A%2F%2Fa.example%2Fx"
        );
        assert_eq!(encode_query_value("a~b-c_d.e"), "a~b-c_d.e");
    }

    #[test]
    fn link_result_redirect_encodes_status_and_extra_params() {
        let response = link_result_redirect(
            "https://www.example.com",
            "ok",
            &[("channel", "UC_x5XG1OV2P6uZZ5FSM9Ttw")],
        )
        .expect("redirect should build");

        assert_eq!(response.status(), actix_web::http::StatusCode::FOUND);
        let location = response
            .headers()
            .get(actix_web::http::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .expect("location header must exist")
            .to_string();
        assert!(location.starts_with("https://www.example.com/link/result?"));

        let parsed = reqwest::Url::parse(&location).expect("location should parse");
        let params: std::collections::HashMap<String, String> =
            parsed.query_pairs().into_owned().collect();
        assert_eq!(params.get("status").map(String::as_str), Some("ok"));
        assert_eq!(
            params.get("channel").map(String::as_str),
            Some("UC_x5XG1OV2P6uZZ5FSM9Ttw")
        );
    }

    #[test]
    fn link_start_request_parses_both_providers() {
        let discord: LinkStartRequest = serde_json::from_str(r#"{"provider":"discord"}"#).unwrap();
        let google: LinkStartRequest = serde_json::from_str(r#"{"provider":"google"}"#).unwrap();
        assert_eq!(discord.provider, LinkProvider::Discord);
        assert_eq!(google.provider, LinkProvider::Google);
        assert!(serde_json::from_str::<LinkStartRequest>(r#"{"provider":"twitch"}"#).is_err());
    }

    fn setup_conn() -> Result<rusqlite::Connection, ServerError> {
        let mut conn = rusqlite::Connection::open_in_memory()?;
        let tran = conn.transaction()?;
        crate::database::migration::run_migration(&tran)?;
        tran.commit()?;
        Ok(conn)
    }

    fn linked_user(discord: Option<u64>) -> User {
        User {
            id: 0,
            youtube: String::from("UC_test_channel"),
            discord,
            coin: 0,
            display: String::from("水星頻道"),
            updated_at: Utc::now(),
            youtube_thumbnail: None,
            sponsor_seen_at: None,
        }
    }

    #[test]
    fn unlink_user_conflicts_when_not_linked() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        // Never linked: no user row at all.
        assert!(matches!(
            unlink_user(42, &tran),
            Err(ServerError::Conflict(reason)) if reason == "not_linked"
        ));

        // A row exists but is bound to nobody: still not linked.
        let mut user = linked_user(None);
        user.insert(&tran)?;
        assert!(matches!(
            unlink_user(42, &tran),
            Err(ServerError::Conflict(reason)) if reason == "not_linked"
        ));

        Ok(())
    }

    #[test]
    fn unlink_user_clears_the_binding() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;

        let mut user = linked_user(Some(42));
        user.insert(&tran)?;
        let before_updated_at = user.updated_at;

        let record = unlink_user(42, &tran)?;

        let unlinked = User::by_youtube("UC_test_channel", &tran)?.expect("row must survive");
        assert_eq!(
            unlinked.discord, None,
            "unlink must clear the discord binding"
        );
        assert!(
            unlinked.updated_at > before_updated_at,
            "unlink must refresh updated_at"
        );

        // A second unlink for the same account now conflicts.
        assert!(matches!(
            unlink_user(42, &tran),
            Err(ServerError::Conflict(reason)) if reason == "not_linked"
        ));

        // The audit record names the action and targets the user row.
        let debug = format!("{record:?}");
        assert!(debug.contains("user.unlink"), "audit action: {debug}");
        assert!(debug.contains(r#"table: Some("user")"#), "target: {debug}");

        Ok(())
    }

    #[test]
    fn bind_user_stores_thumbnail_on_insert_and_update() -> Result<(), ServerError> {
        let mut conn = setup_conn()?;
        let tran = conn.transaction()?;
        let now = Utc::now();

        // Insert branch: a brand-new channel carries the thumbnail.
        bind_user(
            &tran,
            1001,
            "UC_link_new",
            Some("水星頻道"),
            Some("https://example.com/a.png"),
            "test",
            now,
        )?;
        let inserted = User::by_youtube("UC_link_new", &tran)?.expect("inserted row");
        assert_eq!(inserted.discord, Some(1001));
        assert_eq!(
            inserted.youtube_thumbnail.as_deref(),
            Some("https://example.com/a.png")
        );

        // Update branch: an existing channel updates its thumbnail. Cooldown is
        // keyed on the Discord id, so a fresh id (1002) passes.
        bind_user(
            &tran,
            1002,
            "UC_link_new",
            Some("水星頻道"),
            Some("https://example.com/b.png"),
            "test",
            now,
        )?;
        let updated = User::by_youtube("UC_link_new", &tran)?.expect("updated row");
        assert_eq!(updated.discord, Some(1002));
        assert_eq!(
            updated.youtube_thumbnail.as_deref(),
            Some("https://example.com/b.png")
        );

        // Update branch without a thumbnail must not clear the stored URL.
        bind_user(
            &tran,
            1003,
            "UC_link_new",
            Some("水星頻道"),
            None,
            "test",
            now,
        )?;
        let kept = User::by_youtube("UC_link_new", &tran)?.expect("kept row");
        assert_eq!(
            kept.youtube_thumbnail.as_deref(),
            Some("https://example.com/b.png"),
            "a None thumbnail must not overwrite the stored URL"
        );

        // The same Discord id (1003) is now inside its cooldown window.
        assert!(matches!(
            bind_user(&tran, 1003, "UC_link_other", None, None, "test", now),
            Err(ServerError::Conflict(reason)) if reason == "link_cooldown"
        ));

        Ok(())
    }
}
