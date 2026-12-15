use crate::config::CFG_DISCORD_TOKEN;
use crate::error::ServerError;
use crate::webpage::auth;
use crate::youtube;
use actix_web::{HttpRequest, HttpResponse, Responder, get, web};
use futures_util::StreamExt as _;
use futures_util::future;
use futures_util::stream;
use serde::{Deserialize, Serialize};
use serenity::http::Http;
use serenity::model::id::UserId;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};

/// Maximum actor IDs accepted per platform in one request.
const MAX_IDS: usize = 100;
/// Number of platform lookups to run concurrently.
const LOOKUP_CONCURRENCY: usize = 8;
/// Cache lifetime for resolved profiles (names and avatars rarely change).
const PROFILE_CACHE_TTL: Duration = Duration::from_secs(30 * 60);

/// A resolved actor identity, whichever platform it came from.
#[derive(Debug, Clone, Serialize)]
pub struct ActorProfile {
    /// `discord` or `youtube`.
    pub platform: &'static str,
    pub id: String,
    pub handle: String,
    pub avatar_url: String,
}

/// Discord HTTP client used for profile lookups, independent of the bot task.
static HTTP: LazyLock<Http> = LazyLock::new(|| Http::new(&CFG_DISCORD_TOKEN));

/// Resolved Discord profiles keyed by user ID, with the time they were fetched.
static DISCORD_CACHE: LazyLock<RwLock<HashMap<u64, (Instant, ActorProfile)>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Resolved YouTube profiles keyed by channel ID, with the time they were fetched.
static YOUTUBE_CACHE: LazyLock<RwLock<HashMap<String, (Instant, ActorProfile)>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

#[derive(Debug, Deserialize)]
pub struct Query {
    /// Comma-separated Discord user IDs.
    pub ids: Option<String>,
    /// Comma-separated YouTube channel IDs.
    pub youtube: Option<String>,
}

/// Resolve Discord and YouTube actor IDs to names and avatar URLs for the
/// audit viewer.
#[get("/api/audit/actors")]
pub async fn handler(
    req: HttpRequest,
    query: web::Query<Query>,
) -> Result<impl Responder, ServerError> {
    if auth::extract_admin_claims(&req).is_none() {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let discord_ids = parse_ids(query.ids.as_deref().unwrap_or_default());
    let youtube_ids = parse_string_ids(query.youtube.as_deref().unwrap_or_default());

    let (discord_profiles, youtube_profiles) = future::join(
        stream::iter(discord_ids)
            .map(resolve_discord_profile)
            .buffer_unordered(LOOKUP_CONCURRENCY)
            .collect::<Vec<_>>(),
        stream::iter(youtube_ids)
            .map(resolve_youtube_profile)
            .buffer_unordered(LOOKUP_CONCURRENCY)
            .collect::<Vec<_>>(),
    )
    .await;

    let profiles = discord_profiles
        .into_iter()
        .chain(youtube_profiles)
        .flatten()
        .collect::<Vec<ActorProfile>>();

    Ok(HttpResponse::Ok().json(profiles))
}

/// Resolve one Discord user ID through the Discord HTTP client, caching
/// successful lookups for [`PROFILE_CACHE_TTL`].
///
/// Returns `None` when Discord does not know the ID.
async fn resolve_discord_profile(id: u64) -> Option<ActorProfile> {
    if let Some(profile) = cached_discord_profile(id) {
        return Some(profile);
    }

    let user = HTTP.get_user(UserId::from(id)).await.ok()?;

    // Compute the avatar URL before moving `name` out of `user`.
    let avatar_url = user
        .avatar_url()
        .unwrap_or_else(|| user.default_avatar_url());
    let profile = ActorProfile {
        platform: "discord",
        id: id.to_string(),
        handle: user.name,
        avatar_url,
    };

    let mut cache = DISCORD_CACHE.write().unwrap_or_else(|err| err.into_inner());
    cache.insert(id, (Instant::now(), profile.clone()));
    Some(profile)
}

/// Resolve one YouTube channel ID through the listener's authenticated API
/// client, caching successful lookups for [`PROFILE_CACHE_TTL`].
///
/// Returns `None` before the listener has authenticated or when the channel
/// cannot be found.
async fn resolve_youtube_profile(id: String) -> Option<ActorProfile> {
    if let Some(profile) = cached_youtube_profile(&id) {
        return Some(profile);
    }

    let channel = youtube::channel_profile(&id).await?;
    let profile = ActorProfile {
        platform: "youtube",
        id: channel.id,
        handle: channel.name,
        avatar_url: channel.avatar_url,
    };

    let mut cache = YOUTUBE_CACHE.write().unwrap_or_else(|err| err.into_inner());
    cache.insert(id, (Instant::now(), profile.clone()));
    Some(profile)
}

fn cached_discord_profile(id: u64) -> Option<ActorProfile> {
    let cache = DISCORD_CACHE.read().unwrap_or_else(|err| err.into_inner());
    cache
        .get(&id)
        .filter(|(at, _)| at.elapsed() < PROFILE_CACHE_TTL)
        .map(|(_, profile)| profile.clone())
}

fn cached_youtube_profile(id: &str) -> Option<ActorProfile> {
    let cache = YOUTUBE_CACHE.read().unwrap_or_else(|err| err.into_inner());
    cache
        .get(id)
        .filter(|(at, _)| at.elapsed() < PROFILE_CACHE_TTL)
        .map(|(_, profile)| profile.clone())
}

/// Parse a comma-separated Discord ID list, dropping blanks and invalid values,
/// de-duplicating, and capping the result at [`MAX_IDS`].
fn parse_ids(raw: &str) -> Vec<u64> {
    let mut seen = HashSet::new();
    raw.split(',')
        .filter_map(|part| part.trim().parse::<u64>().ok())
        .filter(|id| seen.insert(*id))
        .take(MAX_IDS)
        .collect()
}

/// Parse a comma-separated YouTube channel ID list, dropping blanks,
/// de-duplicating, and capping the result at [`MAX_IDS`].
fn parse_string_ids(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && part.len() <= 128)
        .filter(|part| seen.insert(part.to_string()))
        .take(MAX_IDS)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(platform: &'static str, id: u64) -> ActorProfile {
        ActorProfile {
            platform,
            id: id.to_string(),
            handle: format!("user-{id}"),
            avatar_url: format!("https://example.com/{id}.png"),
        }
    }

    #[test]
    fn parse_ids_dedupes_ignores_invalid_and_caps() {
        assert_eq!(parse_ids("42, 7, 42, x, ,08"), vec![42, 7, 8]);
        assert!(parse_ids("").is_empty());

        let many = (0..150)
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(parse_ids(&many).len(), MAX_IDS);
    }

    #[test]
    fn parse_string_ids_dedupes_and_caps() {
        assert_eq!(parse_string_ids("UCa, UCa, ,UCb"), vec!["UCa", "UCb"]);
        assert!(parse_string_ids("").is_empty());

        let many = (0..150)
            .map(|id| format!("UC{id}"))
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(parse_string_ids(&many).len(), MAX_IDS);
    }

    #[test]
    fn caches_respect_ttl() {
        let fresh_id = u64::MAX - 1;
        let stale_id = u64::MAX - 2;

        {
            let mut cache = DISCORD_CACHE.write().unwrap();
            cache.insert(fresh_id, (Instant::now(), profile("discord", fresh_id)));
            cache.insert(
                stale_id,
                (
                    Instant::now() - PROFILE_CACHE_TTL - Duration::from_secs(1),
                    profile("discord", stale_id),
                ),
            );
        }

        assert_eq!(
            cached_discord_profile(fresh_id).map(|p| p.handle),
            Some(format!("user-{fresh_id}"))
        );
        assert!(cached_discord_profile(stale_id).is_none());
    }
}
