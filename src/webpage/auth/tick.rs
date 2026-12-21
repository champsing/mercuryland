use super::profile::{backfill_profile, discord_profile};
use super::{Claims, PRIVATE_KEY, SESSION_DURATION_SECS, YoutubeConnection, claims_from_token};
use crate::config::CONFIG;
use crate::database::user::User;
use crate::error::ServerError;
use crate::webpage::with_transaction_value;
use actix_web::{HttpResponse, Responder, post, web};
use jwt::SignWithKey;
use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Deserialize)]
struct Request {
    token: String,
}

/// Derive the renewed token's `youtube` claim from the caller's user row: the
/// bound channel when one exists, `None` otherwise. Recomputing it per tick
/// (instead of carrying the old claim over) means an unbind — or a binding
/// made through another path — is reflected within one tick rather than
/// staying frozen at login time.
fn youtube_claim(user: Option<User>) -> Option<YoutubeConnection> {
    user.map(|user| YoutubeConnection {
        id: user.youtube,
        name: user.display,
    })
}

#[post("/v1/auth/tick")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    let Some(claims) = claims_from_token(&request.token) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    // The `youtube` claim is recomputed from the database so an unbind is
    // picked up within one tick; the other personalization claims are carried
    // over from the previous token and only `admin` is recomputed from the
    // current allowlist. Tokens minted before the personalization claims
    // existed (empty `username`, e.g. the legacy code login) get one
    // self-healing Discord lookup per renewal until the profile sticks; tokens
    // that already have a username are renewed without touching the Discord
    // API.
    let discord_id = claims.discord_id;
    let youtube = with_transaction_value(move |transaction| {
        Ok(youtube_claim(User::by_discord(
            discord_id.to_string(),
            transaction,
        )?))
    })
    .await?;

    let needs_profile = claims.username.is_empty();
    let profile = if needs_profile {
        discord_profile(claims.discord_id).await
    } else {
        None
    };
    let refreshed = backfill_profile(
        Claims {
            iat: now,
            exp: now + SESSION_DURATION_SECS,
            discord_id: claims.discord_id,
            admin: CONFIG.discord.admin.contains(&claims.discord_id),
            username: claims.username,
            avatar: claims.avatar,
            youtube,
        },
        profile,
    );
    let token = refreshed.sign_with_key(&*PRIVATE_KEY)?;
    Ok(HttpResponse::Ok().body(token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn user_row() -> User {
        User {
            id: 7,
            youtube: String::from("UC_test_channel"),
            discord: Some(42),
            coin: 5,
            display: String::from("水星頻道"),
            updated_at: Utc::now(),
            youtube_thumbnail: None,
            sponsor_seen_at: None,
        }
    }

    #[test]
    fn youtube_claim_follows_the_user_row() {
        assert_eq!(
            youtube_claim(Some(user_row())),
            Some(YoutubeConnection {
                id: String::from("UC_test_channel"),
                name: String::from("水星頻道"),
            })
        );
    }

    #[test]
    fn youtube_claim_is_none_without_a_user_row() {
        assert_eq!(youtube_claim(None), None);
    }
}
