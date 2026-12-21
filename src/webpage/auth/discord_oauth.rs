use super::{
    Claims, PRIVATE_KEY, SESSION_DURATION_SECS, YoutubeConnection,
    link::{link_channel, link_result_redirect, redirect_response, take_link_intent},
};
use crate::{
    audit::{self, Actor, AuditRecord, Category},
    config::{CONFIG, DiscordOAuthConfig, discord_oauth_config},
    error::ServerError,
};
use actix_web::{HttpRequest, HttpResponse, get, web};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use jwt::SignWithKey;
use rand::RngCore;
use serde::Deserialize;
use serde_json::json;
use std::{
    fmt::Write as _,
    sync::{LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

const STATE_TTL_MINUTES: i64 = 10;
const DISCORD_AUTHORIZE_URL: &str = "https://discord.com/oauth2/authorize";
const DISCORD_TOKEN_URL: &str = "https://discord.com/api/v10/oauth2/token";
const DISCORD_USER_URL: &str = "https://discord.com/api/v10/users/@me";
const DISCORD_CONNECTIONS_URL: &str = "https://discord.com/api/v10/users/@me/connections";

#[derive(Debug, Clone)]
struct PendingState {
    state: String,
    expires_at: DateTime<Utc>,
}

static STATES: LazyLock<Mutex<Vec<PendingState>>> = LazyLock::new(|| Mutex::new(Vec::new()));

fn generate_state() -> String {
    let mut bytes = [0_u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Store a fresh state, dropping any entries that already expired.
fn store_state(states: &mut Vec<PendingState>, state: String, now: DateTime<Utc>) {
    states.retain(|entry| entry.expires_at > now);
    states.push(PendingState {
        state,
        expires_at: now + ChronoDuration::minutes(STATE_TTL_MINUTES),
    });
}

/// Consume a state once. Expired entries are dropped and rejected.
fn take_state(states: &mut Vec<PendingState>, state: &str, now: DateTime<Utc>) -> bool {
    states.retain(|entry| entry.expires_at > now);
    let Some(index) = states.iter().position(|entry| entry.state == state) else {
        return false;
    };
    states.remove(index);
    true
}

fn authorize_url(config: &DiscordOAuthConfig, state: &str) -> Result<String, String> {
    reqwest::Url::parse_with_params(
        DISCORD_AUTHORIZE_URL,
        &[
            ("response_type", "code"),
            ("client_id", config.client_id.as_str()),
            // `connections` lets the login callback embed the YouTube binding
            // in the JWT claims, in addition to serving the link flow.
            ("scope", "identify connections"),
            ("state", state),
            ("redirect_uri", config.redirect_uri.as_str()),
        ],
    )
    .map(|url| url.to_string())
    .map_err(|err| format!("invalid Discord authorize URL: {err}"))
}

#[get("/v1/auth/discord/start")]
pub async fn start_handler() -> HttpResponse {
    let config = match discord_oauth_config() {
        Ok(config) => config,
        Err(err) => {
            log::error!("Discord OAuth start unavailable: {err}");
            return HttpResponse::ServiceUnavailable().body("Discord 登入尚未設定");
        }
    };

    let state = generate_state();
    {
        let mut states = STATES.lock().unwrap_or_else(|err| err.into_inner());
        store_state(&mut states, state.clone(), Utc::now());
    }

    let url = match authorize_url(&config, &state) {
        Ok(url) => url,
        Err(err) => {
            log::error!("Discord OAuth start failed: {err}");
            return HttpResponse::InternalServerError().body("無法建立 Discord 登入連結");
        }
    };

    match redirect_response(&url) {
        Ok(response) => response,
        Err(err) => {
            log::error!("Discord OAuth start failed: {err}");
            HttpResponse::InternalServerError().body("無法建立 Discord 登入連結")
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct DiscordUserPayload {
    id: String,
    #[serde(default)]
    username: String,
    avatar: Option<String>,
}

/// The Discord identity embedded in the login JWT claims.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscordUser {
    pub id: u64,
    pub username: String,
    pub avatar: Option<String>,
}

async fn exchange_code(config: &DiscordOAuthConfig, code: &str) -> Result<String, String> {
    let response = reqwest::Client::new()
        .post(DISCORD_TOKEN_URL)
        .form(&[
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", config.redirect_uri.as_str()),
        ])
        .send()
        .await
        .map_err(|err| format!("Discord token request failed: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Discord token response read failed: {err}"))?;
    if !status.is_success() {
        return Err(format!("Discord token endpoint returned {status}: {body}"));
    }

    let token: TokenResponse = serde_json::from_str(&body)
        .map_err(|err| format!("Discord token response invalid JSON: {err}"))?;
    if token.access_token.trim().is_empty() {
        return Err("Discord token response missing access_token".to_string());
    }
    Ok(token.access_token)
}

/// Parse the Discord `users/@me` payload into a [`DiscordUser`].
///
/// The snowflake `id` is a JSON string and must fit into `u64`; `avatar` is
/// the avatar hash or `null` when the account uses the default avatar.
fn parse_discord_user(payload: &str) -> Result<DiscordUser, String> {
    let user: DiscordUserPayload = serde_json::from_str(payload)
        .map_err(|err| format!("Discord user response invalid JSON: {err}"))?;
    let id = user
        .id
        .parse::<u64>()
        .map_err(|err| format!("Discord user id invalid: {err}"))?;
    Ok(DiscordUser {
        id,
        username: user.username,
        avatar: user.avatar,
    })
}

async fn fetch_discord_user(access_token: &str) -> Result<DiscordUser, String> {
    let response = reqwest::Client::new()
        .get(DISCORD_USER_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|err| format!("Discord user request failed: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Discord user response read failed: {err}"))?;
    if !status.is_success() {
        return Err(format!("Discord user endpoint returned {status}: {body}"));
    }

    parse_discord_user(&body)
}

#[derive(Debug, Deserialize)]
struct DiscordConnection {
    #[serde(rename = "type")]
    kind: String,
    id: String,
    name: String,
    #[serde(default)]
    revoked: bool,
}

/// Parse the Discord connections payload and return the YouTube connection.
///
/// Discord's `connections` endpoint lists the third-party accounts the user
/// has linked in their Discord settings as a bare JSON array; the first
/// non-revoked entry with `type == "youtube"` carries the YouTube channel ID
/// in `id` and the channel name in `name`.
fn find_youtube_connection(payload: &str) -> Result<Option<DiscordConnection>, String> {
    let connections: Vec<DiscordConnection> = serde_json::from_str(payload)
        .map_err(|err| format!("Discord connections response invalid JSON: {err}"))?;
    Ok(connections
        .into_iter()
        .find(|connection| connection.kind == "youtube" && !connection.revoked))
}

async fn fetch_youtube_connection(access_token: &str) -> Result<Option<DiscordConnection>, String> {
    let response = reqwest::Client::new()
        .get(DISCORD_CONNECTIONS_URL)
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|err| format!("Discord connections request failed: {err}"))?;

    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|err| format!("Discord connections response read failed: {err}"))?;
    if !status.is_success() {
        return Err(format!(
            "Discord connections endpoint returned {status}: {body}"
        ));
    }

    find_youtube_connection(&body)
}

#[get("/v1/auth/discord/callback")]
pub async fn callback_handler(
    req: HttpRequest,
    query: web::Query<CallbackQuery>,
) -> Result<HttpResponse, ServerError> {
    let config = match discord_oauth_config() {
        Ok(config) => config,
        Err(err) => {
            log::error!("Discord OAuth callback unavailable: {err}");
            return Ok(HttpResponse::ServiceUnavailable().body("Discord 登入尚未設定"));
        }
    };

    let Some(state) = query.state.as_deref().filter(|value| !value.is_empty()) else {
        return Ok(HttpResponse::Forbidden().body("登入狀態無效或已過期"));
    };

    let login_state_valid = {
        let mut states = STATES.lock().unwrap_or_else(|err| err.into_inner());
        take_state(&mut states, state, Utc::now())
    };
    if login_state_valid {
        return login_callback(req, &config, query.code.as_deref()).await;
    }

    // Not a login state: it might be a channel-link intent created by
    // `POST /v1/link/start` or the Discord `/link` command.
    if let Some(discord_id) = take_link_intent(state, Utc::now()) {
        return link_callback(&config, query.code.as_deref(), discord_id).await;
    }

    Ok(HttpResponse::Forbidden().body("登入狀態無效或已過期"))
}

/// Finish the login flow: exchange the code for a Discord identity, sign a
/// JWT and redirect to the frontend callback page.
async fn login_callback(
    req: HttpRequest,
    config: &DiscordOAuthConfig,
    code: Option<&str>,
) -> Result<HttpResponse, ServerError> {
    let Some(code) = code.filter(|value| !value.is_empty()) else {
        return Ok(HttpResponse::BadRequest().body("缺少授權碼"));
    };

    let access_token = match exchange_code(config, code).await {
        Ok(token) => token,
        Err(err) => {
            log::error!("Discord OAuth token exchange failed: {err}");
            return Ok(HttpResponse::BadGateway().body("Discord 授權失敗，請稍後再試"));
        }
    };

    let user = match fetch_discord_user(&access_token).await {
        Ok(user) => user,
        Err(err) => {
            log::error!("Discord OAuth user fetch failed: {err}");
            return Ok(HttpResponse::BadGateway().body("無法取得 Discord 使用者資訊"));
        }
    };

    // Read the YouTube binding for the personalization claims. A failed or
    // missing connections lookup must not block the login itself.
    let youtube = match fetch_youtube_connection(&access_token).await {
        Ok(Some(connection)) => Some(YoutubeConnection {
            id: connection.id,
            name: connection.name,
        }),
        Ok(None) => None,
        Err(err) => {
            log::warn!("Discord OAuth connections fetch failed during login: {err}");
            None
        }
    };

    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let admin = CONFIG.discord.admin.contains(&user.id);
    let claims = Claims {
        iat: now,
        exp: now + SESSION_DURATION_SECS,
        discord_id: user.id,
        admin,
        username: user.username,
        avatar: user.avatar,
        youtube,
    };
    let token = claims.clone().sign_with_key(&*PRIVATE_KEY)?;

    let peer_ip = req.peer_addr().map(|addr| addr.ip().to_string());
    let actor = if admin {
        Actor::admin(user.id)
    } else {
        Actor::discord(user.id)
    };
    audit::record(
        AuditRecord::new(Category::Auth, actor, "auth.login")
            .source("web:/v1/auth/discord/callback")
            .extra(json!({
                "via": "discord_oauth",
                "admin": admin,
                "youtube_linked": claims.youtube.is_some(),
                "peer_ip": peer_ip,
            })),
    );

    let location = format!(
        "{}/auth/callback#token={}",
        config.web_origin.trim_end_matches('/'),
        token
    );
    redirect_response(&location)
}

/// Finish the channel-link flow started with the `identify connections`
/// scopes: read the YouTube connection attached to the Discord account and
/// bind it to `discord_id`, then redirect to the frontend result page.
async fn link_callback(
    config: &DiscordOAuthConfig,
    code: Option<&str>,
    discord_id: u64,
) -> Result<HttpResponse, ServerError> {
    let Some(code) = code.filter(|value| !value.is_empty()) else {
        log::error!("Discord link callback missing authorization code");
        return link_result_redirect(
            config.web_origin.as_str(),
            "error",
            &[("reason", "exchange_failed")],
        );
    };

    let access_token = match exchange_code(config, code).await {
        Ok(token) => token,
        Err(err) => {
            log::error!("Discord link token exchange failed: {err}");
            return link_result_redirect(
                config.web_origin.as_str(),
                "error",
                &[("reason", "exchange_failed")],
            );
        }
    };

    let connection = match fetch_youtube_connection(&access_token).await {
        Ok(connection) => connection,
        Err(err) => {
            log::error!("Discord link connections fetch failed: {err}");
            return link_result_redirect(
                config.web_origin.as_str(),
                "error",
                &[("reason", "exchange_failed")],
            );
        }
    };

    let Some(connection) = connection else {
        return link_result_redirect(
            config.web_origin.as_str(),
            "error",
            &[("reason", "no_youtube_connection")],
        );
    };

    // 頻道頭貼為 best-effort：監聽器尚未授權時 `channel_profile` 回傳 None，
    // 使用者之後在聊天室留言時監聽器仍會補上頭貼。
    let thumbnail = crate::youtube::channel_profile(&connection.id)
        .await
        .map(|profile| profile.avatar_url);

    match link_channel(
        discord_id,
        &connection.id,
        Some(&connection.name),
        thumbnail.as_deref(),
        "web:discord_connections",
    )
    .await
    {
        Ok(()) => link_result_redirect(
            config.web_origin.as_str(),
            "ok",
            &[("channel", connection.id.as_str())],
        ),
        Err(ServerError::Conflict(_)) => {
            log::info!("Discord link blocked by the binding cooldown for discord {discord_id}");
            link_result_redirect(
                config.web_origin.as_str(),
                "error",
                &[("reason", "cooldown")],
            )
        }
        Err(err) => {
            log::error!(
                "Discord link failed to bind channel {}: {err}",
                connection.id
            );
            link_result_redirect(
                config.web_origin.as_str(),
                "error",
                &[("reason", "link_failed")],
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_config() -> DiscordOAuthConfig {
        DiscordOAuthConfig {
            client_id: "1234567890".to_string(),
            client_secret: "super-secret".to_string(),
            redirect_uri: "https://api.example.com/v1/auth/discord/callback".to_string(),
            web_origin: "https://www.example.com".to_string(),
        }
    }

    #[test]
    fn find_youtube_connection_picks_first_active_youtube_entry() {
        let payload = r#"[
            {"id":"0001","name":"twitchy","type":"twitch","revoked":false},
            {"id":"UC_old_channel","name":"舊頻道","type":"youtube","revoked":true},
            {"id":"UC_active_channel","name":"水星頻道","type":"youtube","revoked":false}
        ]"#;

        let connection = find_youtube_connection(payload)
            .expect("payload should parse")
            .expect("youtube connection should exist");
        assert_eq!(connection.id, "UC_active_channel");
        assert_eq!(connection.name, "水星頻道");
    }

    #[test]
    fn find_youtube_connection_returns_none_without_youtube() {
        let payload = r#"[{"id":"0001","name":"twitchy","type":"twitch","revoked":false}]"#;
        let connection = find_youtube_connection(payload).expect("payload should parse");
        assert!(connection.is_none());

        let empty = find_youtube_connection("[]").expect("empty payload should parse");
        assert!(empty.is_none());
    }

    #[test]
    fn find_youtube_connection_rejects_malformed_payload() {
        assert!(find_youtube_connection("not json").is_err());
    }

    #[test]
    fn parse_discord_user_extracts_id_username_and_avatar() {
        let user = parse_discord_user(
            r#"{"id":"2799128311044255024","username":"惡靈Oreki","avatar":"a_hash","global_name":null}"#,
        )
        .expect("payload should parse");
        assert_eq!(user.id, 2_799_128_311_044_255_024);
        assert_eq!(user.username, "惡靈Oreki");
        assert_eq!(user.avatar.as_deref(), Some("a_hash"));
    }

    #[test]
    fn parse_discord_user_accepts_null_avatar_and_missing_username() {
        let user = parse_discord_user(r#"{"id":"12345","username":"someone","avatar":null}"#)
            .expect("payload should parse");
        assert_eq!(user.id, 12_345);
        assert_eq!(user.avatar, None);

        let minimal = parse_discord_user(r#"{"id":"67890"}"#).expect("payload should parse");
        assert_eq!(minimal.id, 67_890);
        assert_eq!(minimal.username, "");
        assert_eq!(minimal.avatar, None);
    }

    #[test]
    fn parse_discord_user_rejects_malformed_payload_and_bad_id() {
        assert!(parse_discord_user("not json").is_err());
        assert!(parse_discord_user(r#"{"id":"not-a-snowflake"}"#).is_err());
        assert!(parse_discord_user(r#"{"id":"-1"}"#).is_err());
    }

    #[test]
    fn generated_state_is_32_bytes_of_hex() {
        let first = generate_state();
        let second = generate_state();

        assert_eq!(first.len(), 64);
        assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[test]
    fn store_state_prunes_expired_entries() {
        let now = Utc::now();
        let mut states = vec![
            PendingState {
                state: "expired".to_string(),
                expires_at: now - ChronoDuration::seconds(1),
            },
            PendingState {
                state: "alive".to_string(),
                expires_at: now + ChronoDuration::minutes(5),
            },
        ];

        store_state(&mut states, "fresh".to_string(), now);

        let names: Vec<&str> = states.iter().map(|entry| entry.state.as_str()).collect();
        assert_eq!(names, vec!["alive", "fresh"]);
        assert!(states[1].expires_at > now + ChronoDuration::minutes(9));
    }

    #[test]
    fn take_state_is_single_use_and_rejects_expired() {
        let now = Utc::now();
        let mut states = Vec::new();
        store_state(&mut states, "usable".to_string(), now);
        store_state(&mut states, "stale".to_string(), now);
        // Force one entry to be expired.
        for entry in &mut states {
            if entry.state == "stale" {
                entry.expires_at = now - ChronoDuration::seconds(1);
            }
        }

        assert!(take_state(&mut states, "usable", now));
        assert!(!take_state(&mut states, "usable", now));
        assert!(!take_state(&mut states, "stale", now));
        assert!(states.is_empty());
    }

    #[test]
    fn authorize_url_encodes_all_parameters() {
        let config = test_config();
        let url = authorize_url(&config, "abc123").expect("URL should build");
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
        // The redirect URI must be percent-encoded in the raw query string.
        assert!(url.contains("redirect_uri=https%3A%2F%2Fapi.example.com"));
    }
}
