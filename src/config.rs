use chrono::{DateTime, Utc};
use google_youtube3::yup_oauth2::ApplicationSecret;
use serde::{Deserialize, Serialize};
use std::env;
use std::sync::LazyLock;
use std::{fs, sync::RwLock};

#[derive(Debug, Serialize, Deserialize)]
pub struct Config {
    pub discord: DiscordConfig,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DiscordConfig {
    pub admin: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscordOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
    pub web_origin: String,
}

const DEFAULT_WEB_ORIGIN: &str = "https://www.mercuryland.pp.ua";

/// Read Discord OAuth settings from the environment.
///
/// Returns `Err` instead of panicking when a required variable is missing, so
/// the web handlers can respond with 503 rather than taking down a worker.
pub fn discord_oauth_config() -> Result<DiscordOAuthConfig, String> {
    discord_oauth_config_from(|name| env::var(name))
}

fn discord_oauth_config_from<F>(get: F) -> Result<DiscordOAuthConfig, String>
where
    F: Fn(&str) -> Result<String, env::VarError>,
{
    fn required<F>(get: &F, name: &str) -> Result<String, String>
    where
        F: Fn(&str) -> Result<String, env::VarError>,
    {
        get(name)
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("{name} environment variable not set"))
    }

    let client_id = required(&get, "DISCORD_OAUTH_CLIENT_ID")?;
    let client_secret = required(&get, "DISCORD_OAUTH_CLIENT_SECRET")?;
    let redirect_uri = required(&get, "DISCORD_OAUTH_REDIRECT_URI")?;
    let web_origin = web_origin_from(&get);

    Ok(DiscordOAuthConfig {
        client_id,
        client_secret,
        redirect_uri,
        web_origin,
    })
}

/// Read the frontend origin the OAuth callbacks redirect back to.
///
/// Optional; defaults to [`DEFAULT_WEB_ORIGIN`]. Shared by the Discord login
/// flow and both YouTube link flows.
pub fn web_origin() -> String {
    web_origin_from(|name| env::var(name))
}

fn web_origin_from<F>(get: F) -> String
where
    F: Fn(&str) -> Result<String, env::VarError>,
{
    get("WEB_ORIGIN")
        .ok()
        .map(|value| value.trim().trim_end_matches('/').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_WEB_ORIGIN.to_string())
}

/// Read the Google OAuth redirect URI used by the YouTube link flow.
///
/// Required; returns `Err` instead of panicking when the variable is missing,
/// so the web handler can respond with 503.
pub fn google_oauth_redirect_uri() -> Result<String, String> {
    google_oauth_redirect_uri_from(|name| env::var(name))
}

fn google_oauth_redirect_uri_from<F>(get: F) -> Result<String, String>
where
    F: Fn(&str) -> Result<String, env::VarError>,
{
    get("GOOGLE_OAUTH_REDIRECT_URI")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "GOOGLE_OAUTH_REDIRECT_URI environment variable not set".to_string())
}

pub static CONFIG: LazyLock<Config> = LazyLock::new(|| {
    let contents =
        fs::read_to_string("data/config.json").expect("[ERROR] Cannot read config files");
    serde_json::from_str(&contents).expect("[ERROR] Cannot parse config files")
});

// 統一使用 std::env::var 在執行時讀取變數
pub static CFG_DISCORD_TOKEN: LazyLock<String> = LazyLock::new(|| {
    env::var("DISCORD_TOKEN").expect("[ERROR] DISCORD_TOKEN environment variable not set")
});

pub static CFG_YOUTUBE_TOKEN: LazyLock<ApplicationSecret> = LazyLock::new(|| {
    let raw_json =
        env::var("YOUTUBE_TOKEN").expect("[ERROR] YOUTUBE_TOKEN environment variable not set");

    // 建議增加 trim() 以防 GitHub Actions 注入時帶有不可見的換行符
    serde_json::from_str(raw_json.trim()).expect("[ERROR] Cannot parse YOUTUBE_TOKEN")
});

#[derive(Debug, Clone)]
pub struct AuthCode {
    pub code: String,
    pub expires_at: DateTime<Utc>,
    pub discord_id: u64,
}

pub static AUTH_CODE: LazyLock<RwLock<Vec<AuthCode>>> = LazyLock::new(|| RwLock::new(Vec::new()));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discord_token_structure() {
        let token = CFG_DISCORD_TOKEN.clone();
        assert!(!token.is_empty(), "DISCORD_TOKEN should not be empty");

        let parts: Vec<&str> = token.split('.').collect();
        assert!(
            parts.len() == 3,
            "Discord token should contain three sections"
        );

        for part in &parts {
            assert!(
                !part.is_empty(),
                "Each segment of the token should be non-empty"
            );

            assert!(
                part.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_'),
                "Each segment of the token should contain only letters, digits, hyphens, or underscores"
            );
        }
    }

    #[test]
    fn test_youtube_token_parses() {
        // Accessing CFG_YOUTUBE_TOKEN will initialize it and panic if YOUTUBE_TOKEN is not set or invalid JSON.
        let _token = &*CFG_YOUTUBE_TOKEN;
        // Reaching this point means the token was set and parsed successfully.
    }

    #[test]
    fn discord_oauth_config_requires_client_settings() {
        let result = discord_oauth_config_from(|_| Err(env::VarError::NotPresent));
        let err = result.expect_err("missing settings should be an error");
        assert!(err.contains("DISCORD_OAUTH_CLIENT_ID"));
    }

    #[test]
    fn discord_oauth_config_defaults_web_origin() {
        let config = discord_oauth_config_from(|name| match name {
            "DISCORD_OAUTH_CLIENT_ID" => Ok("client-id".to_string()),
            "DISCORD_OAUTH_CLIENT_SECRET" => Ok("client-secret".to_string()),
            "DISCORD_OAUTH_REDIRECT_URI" => Ok("https://api.example/auth".to_string()),
            _ => Err(env::VarError::NotPresent),
        })
        .expect("required variables are present");

        assert_eq!(config.client_id, "client-id");
        assert_eq!(config.client_secret, "client-secret");
        assert_eq!(config.redirect_uri, "https://api.example/auth");
        assert_eq!(config.web_origin, DEFAULT_WEB_ORIGIN);
    }

    #[test]
    fn discord_oauth_config_uses_web_origin_and_trims_slash() {
        let config = discord_oauth_config_from(|name| match name {
            "DISCORD_OAUTH_CLIENT_ID" => Ok(" client-id ".to_string()),
            "DISCORD_OAUTH_CLIENT_SECRET" => Ok("secret".to_string()),
            "DISCORD_OAUTH_REDIRECT_URI" => Ok("https://api.example/auth".to_string()),
            "WEB_ORIGIN" => Ok("https://web.example/".to_string()),
            _ => Err(env::VarError::NotPresent),
        })
        .expect("required variables are present");

        assert_eq!(config.client_id, "client-id");
        assert_eq!(config.web_origin, "https://web.example");
    }

    #[test]
    fn google_oauth_redirect_uri_is_required() {
        let result = google_oauth_redirect_uri_from(|_| Err(env::VarError::NotPresent));
        let err = result.expect_err("missing setting should be an error");
        assert!(err.contains("GOOGLE_OAUTH_REDIRECT_URI"));
    }

    #[test]
    fn google_oauth_redirect_uri_is_trimmed() {
        let value = google_oauth_redirect_uri_from(|name| match name {
            "GOOGLE_OAUTH_REDIRECT_URI" => {
                Ok(" https://api.example/v1/auth/google/callback ".to_string())
            }
            _ => Err(env::VarError::NotPresent),
        })
        .expect("required variable is present");
        assert_eq!(value, "https://api.example/v1/auth/google/callback");
    }

    #[test]
    fn web_origin_defaults_and_trims_slash() {
        assert_eq!(
            web_origin_from(|_| Err(env::VarError::NotPresent)),
            DEFAULT_WEB_ORIGIN
        );
        assert_eq!(
            web_origin_from(|name| match name {
                "WEB_ORIGIN" => Ok("https://web.example/".to_string()),
                _ => Err(env::VarError::NotPresent),
            }),
            "https://web.example"
        );
    }
}
