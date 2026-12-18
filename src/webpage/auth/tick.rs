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
    // only `admin` is recomputed from the current allowlist.
    let refreshed = Claims {
        iat: now,
        exp: now + SESSION_DURATION_SECS,
        discord_id: claims.discord_id,
        admin: CONFIG.discord.admin.contains(&claims.discord_id),
        username: claims.username,
        avatar: claims.avatar,
        youtube: claims.youtube,
    };
    let token = refreshed.sign_with_key(&*PRIVATE_KEY)?;
    Ok(HttpResponse::Ok().body(token))
}
