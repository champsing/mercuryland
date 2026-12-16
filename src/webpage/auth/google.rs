//! Google OAuth2 callback (`GET /v1/auth/google/callback`) for the YouTube
//! channel-link flow.
//!
//! This replaces the old Device Flow path: the user signs in with their Google
//! account on the standard authorization-code flow, and this callback binds
//! the YouTube channel found on that account to the Discord ID carried by the
//! one-time link intent, then redirects to the frontend result page.

use super::link::{
    google_client_credentials, link_channel, link_result_redirect, take_link_intent,
};
use crate::{
    config::{google_oauth_redirect_uri, web_origin},
    error::ServerError,
};
use actix_web::{HttpResponse, get, web};
use chrono::Utc;
use serde::Deserialize;

const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_CHANNELS_URL: &str = "https://www.googleapis.com/youtube/v3/channels";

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
struct ChannelSnippet {
    title: Option<String>,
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

/// Exchange the authorization code for a Google access token.
async fn exchange_code(
    code: &str,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
) -> Result<String, String> {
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
    Ok(token.access_token)
}

/// Parse the YouTube Data API `channels.list` payload and return the first
/// channel's `(id, title)` pair.
///
/// Returns `None` when the payload carries no channel (or one without an ID).
fn parse_channels_payload(payload: &str) -> Result<Option<(String, Option<String>)>, String> {
    let parsed: ChannelsResponse = serde_json::from_str(payload)
        .map_err(|err| format!("Google channels response invalid JSON: {err}"))?;
    Ok(parsed.items.into_iter().next().and_then(|channel| {
        channel
            .id
            .filter(|id| !id.trim().is_empty())
            .map(|id| (id, channel.snippet.and_then(|snippet| snippet.title)))
    }))
}

/// Fetch the YouTube channel owned by the authorized Google account.
///
/// Returns `None` when the account has no channel. Errors (network, non-2xx,
/// malformed JSON) are reported as `Err`.
async fn fetch_own_channel(access_token: &str) -> Result<Option<(String, Option<String>)>, String> {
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
    let Some(discord_id) = take_link_intent(state, Utc::now()) else {
        return Ok(HttpResponse::Forbidden().body("連結狀態無效或已過期"));
    };

    let Some(code) = query.code.as_deref().filter(|value| !value.is_empty()) else {
        log::error!("Google link callback missing authorization code");
        return link_error_redirect("exchange_failed");
    };

    let access_token = match exchange_code(&code, &client_id, &client_secret, &redirect_uri).await {
        Ok(token) => token,
        Err(err) => {
            log::error!("Google link token exchange failed: {err}");
            return link_error_redirect("exchange_failed");
        }
    };

    let channel = match fetch_own_channel(&access_token).await {
        Ok(channel) => channel,
        Err(err) => {
            log::error!("Google link channel fetch failed: {err}");
            None
        }
    };

    let Some((channel_id, title)) = channel else {
        return link_error_redirect("no_channel");
    };

    match link_channel(
        discord_id,
        &channel_id,
        title.as_deref(),
        "web:google_oauth",
    )
    .await
    {
        Ok(()) => link_result_redirect(
            web_origin().as_str(),
            "ok",
            &[("channel", channel_id.as_str())],
        ),
        Err(err) => {
            log::error!("Google link failed to bind channel {channel_id}: {err}");
            link_error_redirect("link_failed")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetch_own_channel_parses_first_item() {
        let payload = r#"{
            "items": [
                {
                    "id": "UC_channel_1",
                    "snippet": {"title": "惡靈 Oreki"}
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
    }

    #[test]
    fn fetch_own_channel_rejects_malformed_payload() {
        assert!(parse_channels_payload("not json").is_err());
    }
}
