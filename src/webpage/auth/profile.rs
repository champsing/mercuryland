use crate::config::CFG_DISCORD_TOKEN;

use super::Claims;
use serenity::http::Http;
use serenity::model::id::UserId;
use std::sync::LazyLock;

/// Discord HTTP client used for profile lookups, independent of the bot task.
static HTTP: LazyLock<Http> = LazyLock::new(|| Http::new(&CFG_DISCORD_TOKEN));

/// The Discord identity pieces embedded in the token's personalization
/// claims.
#[derive(Debug, Clone, PartialEq)]
pub struct DiscordProfile {
    pub username: String,
    /// Discord avatar hash; `None` when the account uses the default avatar.
    pub avatar: Option<String>,
}

/// Fetch a Discord user's name and avatar hash with the bot token.
///
/// Returns `None` when Discord does not know the ID or the lookup fails;
/// callers keep the existing claims and never block login on this.
pub async fn discord_profile(discord_id: u64) -> Option<DiscordProfile> {
    let user = HTTP.get_user(UserId::from(discord_id)).await.ok()?;
    Some(DiscordProfile {
        username: user.name,
        // `avatar` is the raw hash; `ImageHash` renders it as the string the
        // frontend expects.
        avatar: user.avatar.map(|hash| hash.to_string()),
    })
}

/// Fill a token's missing personalization claims from a fetched Discord
/// profile.
///
/// Tokens that already carry a `username` (fresh OAuth logins) are returned
/// untouched; `profile` being `None` (lookup failed) also leaves the claims
/// as they were. A fetched avatar hash only overwrites the claim when Discord
/// actually returned one, so a default avatar never erases a stored hash.
pub fn backfill_profile(claims: Claims, profile: Option<DiscordProfile>) -> Claims {
    let Some(profile) = profile else {
        return claims;
    };
    if !claims.username.is_empty() {
        return claims;
    }
    Claims {
        username: profile.username,
        avatar: profile.avatar.or(claims.avatar),
        ..claims
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(username: &str, avatar: Option<&str>) -> Claims {
        Claims {
            iat: 0,
            exp: 0,
            discord_id: 42,
            admin: true,
            username: username.to_string(),
            avatar: avatar.map(str::to_string),
            youtube: None,
        }
    }

    fn profile(username: &str, avatar: Option<&str>) -> Option<DiscordProfile> {
        Some(DiscordProfile {
            username: username.to_string(),
            avatar: avatar.map(str::to_string),
        })
    }

    #[test]
    fn backfills_username_and_avatar_when_missing() {
        let backed = backfill_profile(claims("", None), profile("惡靈Oreki", Some("a_hash")));

        assert_eq!(backed.username, "惡靈Oreki");
        assert_eq!(backed.avatar.as_deref(), Some("a_hash"));
        assert_eq!(backed.discord_id, 42);
    }

    #[test]
    fn does_not_touch_tokens_with_a_username() {
        let original = claims("既有使用者", Some("old_hash"));
        let backed = backfill_profile(original.clone(), profile("新名稱", Some("new_hash")));

        assert_eq!(backed.username, "既有使用者");
        assert_eq!(backed.avatar.as_deref(), Some("old_hash"));
    }

    #[test]
    fn keeps_claims_when_profile_lookup_failed() {
        let empty = claims("", None);
        let backed = backfill_profile(empty.clone(), None);

        assert_eq!(backed.username, "");
        assert_eq!(backed.avatar, None);

        let original = claims("", Some("old_hash"));
        let backed = backfill_profile(original.clone(), None);

        assert_eq!(backed.username, "");
        assert_eq!(backed.avatar.as_deref(), Some("old_hash"));
    }

    #[test]
    fn fetched_default_avatar_does_not_erase_a_stored_hash() {
        let backed = backfill_profile(claims("", Some("old_hash")), profile("新名稱", None));

        assert_eq!(backed.username, "新名稱");
        assert_eq!(backed.avatar.as_deref(), Some("old_hash"));
    }
}
