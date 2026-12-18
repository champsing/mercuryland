use super::profile::{backfill_profile, discord_profile};
use super::{Claims, PRIVATE_KEY, SESSION_DURATION_SECS, claims_from_token};
use crate::config::CONFIG;
use crate::error::ServerError;
use actix_web::{HttpResponse, Responder, post, web};
use jwt::SignWithKey;
use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Deserialize)]
struct Request {
    token: String,
}

#[post("/v1/auth/tick")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();

    let Some(claims) = claims_from_token(&request.token) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    // The personalization claims are carried over from the previous token;
    // only `admin` is recomputed from the current allowlist. Tokens minted
    // before the personalization claims existed (empty `username`, e.g. the
    // legacy code login) get one self-healing Discord lookup per renewal
    // until the profile sticks; tokens that already have a username are
    // renewed without touching the Discord API.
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
            youtube: claims.youtube,
        },
        profile,
    );
    let token = refreshed.sign_with_key(&*PRIVATE_KEY)?;
    Ok(HttpResponse::Ok().body(token))
}
