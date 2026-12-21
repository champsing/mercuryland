mod chat;
mod video;

use crate::{
    config::CONFIG,
    database::{self, config::Config},
    discord,
    error::ServerError,
};
use google_youtube3::{
    YouTube,
    api::Video,
    common::Connector,
    hyper_rustls, hyper_util,
    yup_oauth2::{
        authenticator::AuthorizedUserAuthenticator, authorized_user::AuthorizedUserSecret,
    },
};
use regex::Regex;
use serde::Serialize;
use serenity::all::CreateMessage;
use std::{
    fs,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use video as h;

/// Where the listener reads its OAuth credentials from; the file is written
/// by the listener authorization flow in `src/webpage/auth/google.rs`.
const LISTENER_SECRET_PATH: &str = "data/youtube.secret";

/// Whether the first admin has already been notified that the listener lacks
/// valid credentials. `main.rs` restarts this task every 60 seconds, so the
/// flag keeps the direct message from turning into spam while the listener
/// waits for authorization.
static UNAUTHORIZED_NOTICE_SENT: AtomicBool = AtomicBool::new(false);

/// The authenticated YouTube API client, shared with the web task for
/// channel-profile lookups in the audit viewer.
pub type YoutubeApi =
    YouTube<hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>>;

static API: OnceLock<YoutubeApi> = OnceLock::new();

/// A YouTube channel's public identity, used to render audit actors.
#[derive(Debug, Clone, Serialize)]
pub struct ChannelProfile {
    pub id: String,
    pub name: String,
    pub avatar_url: String,
}

/// Resolve a YouTube channel ID to its display name and avatar URL.
///
/// Returns `None` before the listener has completed authentication or when the
/// channel cannot be found.
pub async fn channel_profile(channel_id: &str) -> Option<ChannelProfile> {
    let api = API.get()?;
    let (_, response) = api
        .channels()
        .list(&vec!["snippet".to_string()])
        .add_id(channel_id)
        .doit()
        .await
        .ok()?;

    let snippet = response.items?.into_iter().next()?.snippet?;
    let title = snippet.title?;
    // 240px 的中尺寸頭貼比 88px 的預設頭貼清楚；缺中尺寸時退回預設。
    let thumbnails = snippet.thumbnails?;
    let avatar_url = thumbnails
        .medium
        .and_then(|thumbnail| thumbnail.url)
        .or_else(|| thumbnails.default.and_then(|thumbnail| thumbnail.url))?;
    Some(ChannelProfile {
        id: channel_id.to_string(),
        name: title,
        avatar_url,
    })
}

fn fetch_youtube_channel_id() -> Result<String, ServerError> {
    let mut connection = database::get_connection()?;
    let transaction = connection.transaction()?;
    let id = Config::YoutubeChannelId
        .get(&transaction)
        .map_err(|_| ServerError::Internal("Fetch ID failed".into()))?
        .expect("No ID found");
    transaction.commit()?;
    Ok(id)
}

/// Direct-message the first admin once per process, asking them to
/// re-authorize the listener from the settings page.
async fn notify_listener_unauthorized() {
    if UNAUTHORIZED_NOTICE_SENT.swap(true, Ordering::SeqCst) {
        return; // already notified in this process
    }

    let receiver = discord::Receiver::UserId(CONFIG.discord.admin[0]);
    let message = CreateMessage::new().content(
        "YouTube 監聽器尚未完成授權（找不到可用的 YouTube 授權檔案）。請到水星樂園的設定頁按下「授權 YouTube 監聽器」重新授權。",
    );
    let notice = receiver.message(message);
    match tokio::time::timeout(Duration::from_secs(30), notice).await {
        Ok(Ok(_)) => (),
        Ok(Err(err)) => log::error!("Failed to notify the admin about the listener: {err}"),
        Err(_) => log::error!("Timed out notifying the admin about the listener"),
    }
}

/// Read the listener's OAuth credentials written by the web listener
/// authorization flow.
///
/// The file holds an `AuthorizedUserSecret` JSON document (client id/secret
/// plus an offline refresh token). A missing or unreadable file — for example
/// a leftover token store from the removed Device Flow — fails the task so
/// `main.rs` retries after 60 seconds, once the admin has re-authorized.
async fn read_listener_secret() -> Result<AuthorizedUserSecret, ServerError> {
    let contents = match fs::read_to_string(LISTENER_SECRET_PATH) {
        Ok(contents) => contents,
        Err(err) => {
            log::error!("Cannot read {LISTENER_SECRET_PATH}: {err}");
            notify_listener_unauthorized().await;
            return Err(ServerError::Internal(
                "YouTube listener has no stored credentials".into(),
            ));
        }
    };

    let secret: Result<AuthorizedUserSecret, serde_json::Error> = serde_json::from_str(&contents);
    match secret {
        Ok(secret) => Ok(secret),
        Err(err) => {
            log::error!("{LISTENER_SECRET_PATH} is not a valid authorized-user secret: {err}");
            notify_listener_unauthorized().await;
            Err(ServerError::Internal(
                "YouTube listener credentials are invalid".into(),
            ))
        }
    }
}

pub async fn run() -> Result<(), ServerError> {
    let secret = read_listener_secret().await?;

    // AuthorizedUserAuthenticator only exchanges the stored refresh token for
    // access tokens; no interactive flow is ever started here.
    let auth = AuthorizedUserAuthenticator::builder(secret).build().await?;

    let client = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new())
        .build(
            hyper_rustls::HttpsConnectorBuilder::new()
                .with_native_roots()?
                .https_only()
                .enable_all_versions()
                .build(),
        );
    let api = YouTube::new(client, auth);
    // verify the stored credential by issuing one request
    let _ = api
        .channels()
        .list(&vec!["snippet".into()])
        .mine(true)
        .doit()
        .await?;
    // Publish the client only after the credential check succeeds, so audit
    // lookups never run against an unverified client.
    let _ = API.set(api.clone());

    println!("YouTube authentication complete");

    // 用一個 block 把資料庫操作包起來
    let channel_id = fetch_youtube_channel_id()?;

    loop {
        tokio::select! {
            res = async {
                // 注意：這裡直接使用上面拿到的 channel_id (String)
                if let Some(id) = get_broadcast_id(&api, channel_id.clone()).await? {
                    if let Some(video) = video_from_id(&api, &id).await? {
                        h::chat::handle(&api, &video).await?;
                    }
                }
                tokio::time::sleep(Duration::from_secs(60)).await;
                Ok::<(), ServerError>(())
            } => res?,
            _ = tokio::signal::ctrl_c() => {
                log::info!("youtube listener shutting down");
                return Ok(());
            }
        }
    }
}

/**
 * return None if no broadcast available
 */
async fn get_broadcast_id<C>(
    _: &YouTube<C>,
    channel: String,
) -> Result<Option<String>, ServerError> {
    let response =
        reqwest::get(format!("https://www.youtube.com/channel/{}/live", channel)).await?;
    let text = response.text().await?;

    match parse_broadcast_id(&text) {
        Some(id) => Ok(Some(id)),
        None => {
            if text.matches("\"isLive\":true").count() >= 2 {
                log::error!("broadcast is ready but no id found");
            }
            Ok(None)
        }
    }
}

/// Extracts the live broadcast video id from the raw `/channel/{id}/live` HTML.
///
/// A live page carries at least two `"isLive":true` markers; the video id is
/// embedded as `video_id=…"}` in a player URL. Returns `None` when the page is
/// not live or the id cannot be located.
fn parse_broadcast_id(text: &str) -> Option<String> {
    if text.matches("\"isLive\":true").count() < 2 {
        return None;
    }

    let re = Regex::new(r#"video_id=([_0-9a-zA-Z]*)"}"#).unwrap();
    re.captures(text).map(|captures| captures[1].to_string())
}

async fn video_from_id<C>(api: &YouTube<C>, id: &String) -> Result<Option<Video>, ServerError>
where
    C: Connector,
{
    let part = vec!["liveStreamingDetails".into()];
    let (_, res) = api.videos().list(&part).add_id(id).doit().await?;

    if let Some(videos) = res.items {
        if let Some(video) = videos.into_iter().next() {
            // select the first broadcast available
            return Ok(Some(video));
        }
    }

    return Ok(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_broadcast_id() {
        let html = r#"..."isLive":true... "isLive":true... "video_id=AbC_123_x"}..."#;
        assert_eq!(parse_broadcast_id(html).as_deref(), Some("AbC_123_x"));
    }

    #[test]
    fn returns_none_when_not_live() {
        // Only a single isLive marker: the channel is not broadcasting.
        let html = r#""isLive":true "video_id=AbC_123"}"#;
        assert_eq!(parse_broadcast_id(html), None);
    }

    #[test]
    fn returns_none_when_live_but_no_video_id() {
        let html = r#""isLive":true "isLive":true no video id here"#;
        assert_eq!(parse_broadcast_id(html), None);
    }
}
