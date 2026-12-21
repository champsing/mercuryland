//! Google OAuth2 callback (`GET /v1/auth/google/callback`) shared by the
//! YouTube channel-link flow and the listener authorization flow.
//!
//! Both flows sign in on the standard authorization-code flow. The callback
//! first tries to consume the state as a one-time link intent: when it
//! matches, the YouTube channel found on that Google account is bound to the
//! Discord ID carried by the intent. Otherwise the state is consumed as a
//! listener authorization state and the offline refresh token is written to
//! `data/youtube.secret` for the listener. Any other state is rejected.

use super::{
    extract_admin_claims,
    link::{
        google_client_credentials, link_channel, link_result_redirect, take_link_intent,
        take_listener_state,
    },
};
use crate::{
    audit::{self, Actor, AuditRecord, Category},
    config::{google_oauth_redirect_uri, web_origin},
    error::ServerError,
    webpage::run_blocking,
};
use actix_web::{HttpRequest, HttpResponse, get, web};
use chrono::{DateTime, SecondsFormat, Utc};
use google_youtube3::yup_oauth2::authorized_user::AuthorizedUserSecret;
use serde::Deserialize;
use serde_json::json;
use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::Path,
    time::SystemTime,
};
// `OpenOptionsExt::mode` exists only on Unix; on other platforms the secret
// file lands with the default permissions (no equivalent of a POSIX mode).
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_CHANNELS_URL: &str = "https://www.googleapis.com/youtube/v3/channels";
/// Where the listener reads its OAuth credentials from; must match
/// `src/youtube/mod.rs`.
const LISTENER_SECRET_PATH: &str = "data/youtube.secret";

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    /// Only issued with `access_type=offline` + `prompt=consent`; the listener
    /// branch requires it, the link branch does not.
    #[serde(default)]
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChannelThumbnail {
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChannelThumbnails {
    #[serde(default)]
    medium: Option<ChannelThumbnail>,
    #[serde(default)]
    default: Option<ChannelThumbnail>,
}

#[derive(Debug, Deserialize)]
struct ChannelSnippet {
    title: Option<String>,
    thumbnails: Option<ChannelThumbnails>,
}

#[derive(Debug, Deserialize)]
struct ChannelItem {
    id: Option<String>,
    snippet: Option<ChannelSnippet>,
}

#[derive(Debug, Deserialize)]
struct ChannelsResponse {
    #[serde(default)]
    items: Vec<ChannelItem>,
}

/// Exchange the authorization code for a Google token response.
async fn exchange_code(
    code: &str,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
) -> Result<TokenResponse, String> {
    let response = reqwest::Client::new()
        .post(GOOGLE_TOKEN_URL)
        .form(&[
            ("code", code),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|err| format!("Google token request failed: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Google token response read failed: {err}"))?;
    if !status.is_success() {
        return Err(format!("Google token endpoint returned {status}: {body}"));
    }

    let token: TokenResponse = serde_json::from_str(&body)
        .map_err(|err| format!("Google token response invalid JSON: {err}"))?;
    if token.access_token.trim().is_empty() {
        return Err("Google token response missing access_token".to_string());
    }
    Ok(token)
}

/// Parse the YouTube Data API `channels.list` payload and return the first
/// channel's `(id, title, thumbnail_url)` tuple. The thumbnail prefers the
/// `medium` resolution and falls back to `default` (both optional).
///
/// Returns `None` when the payload carries no channel (or one without an ID).
fn parse_channels_payload(
    payload: &str,
) -> Result<Option<(String, Option<String>, Option<String>)>, String> {
    let parsed: ChannelsResponse = serde_json::from_str(payload)
        .map_err(|err| format!("Google channels response invalid JSON: {err}"))?;
    Ok(parsed.items.into_iter().next().and_then(|channel| {
        channel.id.filter(|id| !id.trim().is_empty()).map(|id| {
            let (title, thumbnail) = match channel.snippet {
                Some(snippet) => {
                    let title = snippet.title;
                    let thumbnail = snippet.thumbnails.and_then(|thumbnails| {
                        thumbnails
                            .medium
                            .and_then(|medium| medium.url)
                            .or_else(|| thumbnails.default.and_then(|default| default.url))
                    });
                    (title, thumbnail)
                }
                None => (None, None),
            };
            (id, title, thumbnail)
        })
    }))
}

/// Fetch the YouTube channel owned by the authorized Google account.
///
/// Returns `None` when the account has no channel. Errors (network, non-2xx,
/// malformed JSON) are reported as `Err`.
async fn fetch_own_channel(
    access_token: &str,
) -> Result<Option<(String, Option<String>, Option<String>)>, String> {
    let response = reqwest::Client::new()
        .get(GOOGLE_CHANNELS_URL)
        .query(&[("part", "snippet"), ("mine", "true")])
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|err| format!("Google channels request failed: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Google channels response read failed: {err}"))?;
    if !status.is_success() {
        return Err(format!(
            "Google channels endpoint returned {status}: {body}"
        ));
    }

    parse_channels_payload(&body)
}

/// Build the `AuthorizedUserSecret` JSON document yup-oauth2 expects in
/// `data/youtube.secret`.
fn authorized_user_secret_json(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<String, String> {
    let secret = AuthorizedUserSecret {
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        refresh_token: refresh_token.to_string(),
        key_type: "authorized_user".to_string(),
    };
    serde_json::to_string(&secret)
        .map_err(|err| format!("authorized user secret serialization failed: {err}"))
}

/// Atomically write `payload` to `path` with mode `0600`.
///
/// The bytes go to a sibling `*.tmp` file first and are renamed into place
/// only after a full write, so the listener can never read a half-written
/// secret.
fn write_secret_file(path: &Path, payload: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| format!("{} has no parent directory", path.display()))?;
    let file_name = path
        .file_name()
        .ok_or_else(|| format!("{} is not a file path", path.display()))?;
    let temp = parent.join(format!("{}.tmp", file_name.to_string_lossy()));

    fs::create_dir_all(parent)
        .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    let write_result = (|| -> std::io::Result<()> {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        options.mode(0o600);
        let mut file = options.open(&temp)?;
        file.write_all(payload.as_bytes())?;
        file.sync_all()
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot write {}: {err}", temp.display()));
    }

    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("cannot replace {}: {err}", path.display()));
    }
    Ok(())
}

/// Persist the listener's offline credentials to `data/youtube.secret`.
fn persist_listener_secret(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Result<(), String> {
    let payload = authorized_user_secret_json(client_id, client_secret, refresh_token)?;
    write_secret_file(Path::new(LISTENER_SECRET_PATH), &payload)
}

/// 302-redirect to the frontend result page with an error reason.
fn link_error_redirect(reason: &str) -> Result<HttpResponse, ServerError> {
    link_result_redirect(web_origin().as_str(), "error", &[("reason", reason)])
}

#[get("/v1/auth/google/callback")]
pub async fn callback_handler(
    query: web::Query<CallbackQuery>,
) -> Result<HttpResponse, ServerError> {
    let redirect_uri = match google_oauth_redirect_uri() {
        Ok(uri) => uri,
        Err(err) => {
            log::error!("Google OAuth callback unavailable: {err}");
            return Ok(HttpResponse::ServiceUnavailable().body("連結功能尚未設定"));
        }
    };
    let (client_id, client_secret) = match google_client_credentials() {
        Ok(credentials) => credentials,
        Err(err) => {
            log::error!("Google OAuth callback unavailable: {err}");
            return Ok(HttpResponse::ServiceUnavailable().body("連結功能尚未設定"));
        }
    };

    let Some(state) = query.state.as_deref().filter(|value| !value.is_empty()) else {
        return Ok(HttpResponse::Forbidden().body("連結狀態無效或已過期"));
    };

    // Link intents keep priority so the channel-link flow is unaffected; a
    // listener state is only tried afterwards, and anything else is rejected.
    if let Some(discord_id) = take_link_intent(state, Utc::now()) {
        return link_callback(
            &redirect_uri,
            &client_id,
            &client_secret,
            query.code.as_deref(),
            discord_id,
        )
        .await;
    }
    if take_listener_state(state, Utc::now()) {
        return listener_callback(
            &redirect_uri,
            &client_id,
            &client_secret,
            query.code.as_deref(),
        )
        .await;
    }

    Ok(HttpResponse::Forbidden().body("連結狀態無效或已過期"))
}

/// Finish the channel-link flow: exchange the code for an access token, read
/// the YouTube channel owned by that Google account and bind it to the
/// Discord ID carried by the consumed link intent.
async fn link_callback(
    redirect_uri: &str,
    client_id: &str,
    client_secret: &str,
    code: Option<&str>,
    discord_id: u64,
) -> Result<HttpResponse, ServerError> {
    let Some(code) = code.filter(|value| !value.is_empty()) else {
        log::error!("Google link callback missing authorization code");
        return link_error_redirect("exchange_failed");
    };

    let token = match exchange_code(&code, client_id, client_secret, redirect_uri).await {
        Ok(token) => token,
        Err(err) => {
            log::error!("Google link token exchange failed: {err}");
            return link_error_redirect("exchange_failed");
        }
    };

    let channel = match fetch_own_channel(&token.access_token).await {
        Ok(channel) => channel,
        Err(err) => {
            log::error!("Google link channel fetch failed: {err}");
            None
        }
    };

    let Some((channel_id, title, thumbnail)) = channel else {
        return link_error_redirect("no_channel");
    };

    match link_channel(
        discord_id,
        &channel_id,
        title.as_deref(),
        thumbnail.as_deref(),
        "web:google_oauth",
    )
    .await
    {
        Ok(()) => link_result_redirect(
            web_origin().as_str(),
            "ok",
            &[("channel", channel_id.as_str())],
        ),
        Err(ServerError::Conflict(_)) => {
            log::info!("Google link blocked by the binding cooldown for discord {discord_id}");
            link_error_redirect("cooldown")
        }
        Err(err) => {
            log::error!("Google link failed to bind channel {channel_id}: {err}");
            link_error_redirect("link_failed")
        }
    }
}

/// Finish the listener authorization flow: exchange the code for tokens and
/// persist the offline refresh token to `data/youtube.secret`, where
/// `youtube::run` picks it up on its next start (the restart loop retries
/// every 60 seconds).
async fn listener_callback(
    redirect_uri: &str,
    client_id: &str,
    client_secret: &str,
    code: Option<&str>,
) -> Result<HttpResponse, ServerError> {
    let Some(code) = code.filter(|value| !value.is_empty()) else {
        log::error!("Google listener callback missing authorization code");
        return link_error_redirect("exchange_failed");
    };

    let token = match exchange_code(&code, client_id, client_secret, redirect_uri).await {
        Ok(token) => token,
        Err(err) => {
            log::error!("Google listener token exchange failed: {err}");
            return link_error_redirect("exchange_failed");
        }
    };

    let Some(refresh_token) = token.refresh_token.filter(|value| !value.trim().is_empty()) else {
        log::error!("Google listener authorization returned no refresh token");
        return link_error_redirect("no_refresh_token");
    };

    match persist_listener_secret(client_id, client_secret, &refresh_token) {
        Ok(()) => {
            audit::record(
                AuditRecord::new(
                    Category::Auth,
                    Actor::system("youtube_listener"),
                    "auth.youtube_listener_authorized",
                )
                .source("web:/v1/auth/google/callback")
                .extra(json!({ "scope": "youtube.readonly" })),
            );
            link_result_redirect(web_origin().as_str(), "ok", &[("listener", "1")])
        }
        Err(err) => {
            log::error!("Google listener failed to write {LISTENER_SECRET_PATH}: {err}");
            link_error_redirect("link_failed")
        }
    }
}

/// Render a filesystem modification time as an RFC 3339 UTC timestamp with
/// whole-second precision, e.g. `2026-12-18T02:00:00+00:00`.
fn mtime_to_rfc3339(modified: SystemTime) -> String {
    let timestamp: DateTime<Utc> = modified.into();
    timestamp.to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// Report when `path` was last written, rendered as RFC 3339; `None` when the
/// file does not exist yet (or its metadata cannot be read).
fn listener_authorized_at(path: &Path) -> Option<String> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(mtime_to_rfc3339(modified))
}

/// `GET /v1/auth/google/listener/status`: report when the listener's refresh
/// token was last persisted, so the settings card can show the previous
/// authorization date. The timestamp is the modification time of
/// `data/youtube.secret`; `authorized_at` is `null` while it does not exist.
/// Admin only.
#[get("/v1/auth/google/listener/status")]
pub async fn listener_status_handler(req: HttpRequest) -> Result<HttpResponse, ServerError> {
    if extract_admin_claims(&req).is_none() {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let authorized_at =
        run_blocking(|| Ok(listener_authorized_at(Path::new(LISTENER_SECRET_PATH)))).await?;

    Ok(HttpResponse::Ok().json(json!({ "authorized_at": authorized_at })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{SubsecRound, TimeZone};
    use std::time::Duration;

    #[test]
    fn fetch_own_channel_parses_first_item() {
        let payload = r#"{
            "items": [
                {
                    "id": "UC_channel_1",
                    "snippet": {
                        "title": "惡靈 Oreki",
                        "thumbnails": {
                            "default": {"url": "https://example.com/default.jpg"},
                            "medium": {"url": "https://example.com/medium.jpg"}
                        }
                    }
                },
                {
                    "id": "UC_channel_2",
                    "snippet": {"title": "second"}
                }
            ]
        }"#;

        let channel = parse_channels_payload(payload)
            .expect("payload should parse")
            .expect("channel should exist");
        assert_eq!(channel.0, "UC_channel_1");
        assert_eq!(channel.1.as_deref(), Some("惡靈 Oreki"));
        assert_eq!(
            channel.2.as_deref(),
            Some("https://example.com/medium.jpg"),
            "medium thumbnail is preferred"
        );
    }

    #[test]
    fn fetch_own_channel_returns_none_without_items_or_id() {
        assert!(
            parse_channels_payload(r#"{"items": []}"#)
                .expect("parse")
                .is_none()
        );
        assert!(
            parse_channels_payload(r#"{"items": [{"snippet": {"title": "no id"}}]}"#)
                .expect("parse")
                .is_none()
        );
    }

    #[test]
    fn fetch_own_channel_allows_missing_title() {
        let channel = parse_channels_payload(r#"{"items": [{"id": "UC_x"}]}"#)
            .expect("parse")
            .expect("channel should exist");
        assert_eq!(channel.0, "UC_x");
        assert_eq!(channel.1, None);
        assert_eq!(channel.2, None);
    }

    #[test]
    fn fetch_own_channel_falls_back_to_default_thumbnail() {
        let channel = parse_channels_payload(
            r#"{"items": [{"id": "UC_x", "snippet": {"thumbnails": {"default": {"url": "https://example.com/default.jpg"}}}}]}"#,
        )
        .expect("parse")
        .expect("channel should exist");
        assert_eq!(
            channel.2.as_deref(),
            Some("https://example.com/default.jpg")
        );
    }

    #[test]
    fn fetch_own_channel_rejects_malformed_payload() {
        assert!(parse_channels_payload("not json").is_err());
    }

    #[test]
    fn authorized_user_secret_json_has_the_document_shape_yup_oauth2_expects() {
        let payload =
            authorized_user_secret_json("id.apps.googleusercontent.com", "secret", "1//refresh")
                .expect("payload should serialize");

        let parsed: serde_json::Value = serde_json::from_str(&payload).expect("valid JSON");
        assert_eq!(parsed["client_id"], "id.apps.googleusercontent.com");
        assert_eq!(parsed["client_secret"], "secret");
        assert_eq!(parsed["refresh_token"], "1//refresh");
        assert_eq!(parsed["type"], "authorized_user");
    }

    #[test]
    fn write_secret_file_replaces_contents_and_sets_mode_0600() {
        let dir = std::env::temp_dir().join(format!(
            "mercury_listener_secret_test_{}",
            std::process::id()
        ));
        let path = dir.join("youtube.secret");
        let _ = fs::remove_dir_all(&dir);

        write_secret_file(&path, r#"{"refresh_token":"1//a"}"#).expect("first write");
        assert_eq!(
            fs::read_to_string(&path).expect("read back"),
            r#"{"refresh_token":"1//a"}"#
        );
        // The temp file must never survive a successful write.
        assert!(!dir.join("youtube.secret.tmp").exists());

        write_secret_file(&path, r#"{"refresh_token":"1//b"}"#).expect("replace");
        assert_eq!(
            fs::read_to_string(&path).expect("read back"),
            r#"{"refresh_token":"1//b"}"#
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("metadata").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mtime_to_rfc3339_renders_whole_seconds_with_utc_offset() {
        let timestamp = Utc.with_ymd_and_hms(2026, 12, 18, 2, 0, 0).unwrap();
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(timestamp.timestamp() as u64);
        assert_eq!(mtime_to_rfc3339(modified), "2026-12-18T02:00:00+00:00");

        // Sub-second precision is truncated, never rounded into the next second.
        let with_millis = modified + Duration::from_millis(999);
        assert_eq!(mtime_to_rfc3339(with_millis), "2026-12-18T02:00:00+00:00");
    }

    #[test]
    fn listener_authorized_at_reports_the_existing_file_mtime() {
        let dir = std::env::temp_dir().join(format!(
            "mercury_listener_status_test_{}",
            std::process::id()
        ));
        let path = dir.join("youtube.secret");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        fs::write(&path, "{}").expect("write temp secret");

        let authorized_at = listener_authorized_at(&path).expect("file exists");
        let parsed = DateTime::parse_from_rfc3339(&authorized_at).expect("RFC 3339");
        let modified: DateTime<Utc> = fs::metadata(&path)
            .expect("metadata")
            .modified()
            .expect("mtime")
            .into();
        assert_eq!(parsed, modified.trunc_subsecs(0));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn listener_authorized_at_is_none_without_the_secret_file() {
        let path = std::env::temp_dir().join(format!(
            "mercury_listener_status_missing_{}.secret",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        assert!(listener_authorized_at(&path).is_none());
    }
}
