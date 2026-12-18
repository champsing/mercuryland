use crate::{
    audit::{self, Actor, AuditRecord, Category},
    config::{AUTH_CODE, AuthCode},
    error::ServerError,
};

use super::profile::{backfill_profile, discord_profile};
use super::{Claims, PRIVATE_KEY, SESSION_DURATION_SECS};
use actix_web::{HttpRequest, HttpResponse, Responder, post, web};
use chrono::{DateTime, Utc};
use jwt::SignWithKey;
use serde::Deserialize;
use serde_json::json;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Deserialize)]
struct Request {
    code: String,
    ip: String,
}

fn struct_claims(discord_id: u64) -> Claims {
    let now = Duration::as_secs(
        &SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("Can't get time"),
    );
    // Base claims for the legacy code login: the personalization fields start
    // empty and `backfill_profile` fills them in when the Discord lookup
    // succeeds.
    Claims {
        iat: now,
        exp: now + SESSION_DURATION_SECS,
        discord_id,
        admin: true,
        username: String::new(),
        avatar: None,
        youtube: None,
    }
}

/// Consume `code` from `codes`, dropping expired entries.
///
/// Returns the Discord user ID the code was issued to, or `None` when no
/// unexpired code matched.
fn take_code(codes: &mut Vec<AuthCode>, code: &str, now: DateTime<Utc>) -> Option<u64> {
    codes.retain(|entry| entry.expires_at > now);
    let index = codes.iter().position(|entry| entry.code == code)?;
    Some(codes.remove(index).discord_id)
}

#[post("/v1/auth/login")]
pub async fn login_handler(
    req: HttpRequest,
    request: web::Json<Request>,
) -> Result<impl Responder, ServerError> {
    let now = Utc::now();
    let peer_ip = req.peer_addr().map(|addr| addr.ip().to_string());

    let discord_id = {
        let mut codes = AUTH_CODE
            .write()
            .map_err(|err| ServerError::Internal(format!("auth code lock poisoned: {}", err)))?;
        take_code(&mut codes, &request.code, now)
    };

    let Some(discord_id) = discord_id else {
        audit::record(
            AuditRecord::new(Category::Auth, Actor::anonymous(), "auth.login_failed")
                .source("web:/v1/auth/login")
                .extra(json!({
                    "ip": request.ip,
                    "peer_ip": peer_ip,
                    "code_sha256": audit::hash_secret(&request.code),
                    "reason": "invalid_expired_or_used",
                })),
        );
        return Ok(HttpResponse::Forbidden().finish());
    };

    // Best-effort profile lookup: a failed query keeps the personalization
    // claims empty and the login still succeeds.
    let profile = discord_profile(discord_id).await;
    let claims = backfill_profile(struct_claims(discord_id), profile);
    let token = claims.clone().sign_with_key(&*PRIVATE_KEY)?;

    audit::record(
        AuditRecord::new(Category::Auth, Actor::admin(discord_id), "auth.login")
            .source("web:/v1/auth/login")
            .extra(json!({
                "ip": request.ip,
                "peer_ip": peer_ip,
                "code_sha256": audit::hash_secret(&request.code),
                "exp": claims.exp,
            })),
    );

    let iat_date_string = DateTime::from_timestamp(claims.iat as i64, 0)
        .expect("Can't get time")
        .to_string();
    let exp_date_string = DateTime::from_timestamp(claims.exp as i64, 0)
        .expect("Can't get time")
        .to_string();
    let log = format!(
        "[Login] Discord code login on {iat} at {ip}, whose session expires on {exp}.",
        iat = iat_date_string,
        ip = request.ip,
        exp = exp_date_string,
    );
    log::info!("{}", log);

    Ok(HttpResponse::Ok().body(token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    fn auth_code(code: &str, discord_id: u64, expires_at: DateTime<Utc>) -> AuthCode {
        AuthCode {
            code: code.to_string(),
            expires_at,
            discord_id,
        }
    }

    #[test]
    fn take_code_returns_discord_id_and_removes_code() {
        let now = Utc::now();
        let mut codes = vec![
            auth_code("AAAAAAAA", 100, now + ChronoDuration::minutes(30)),
            auth_code("BBBBBBBB", 200, now + ChronoDuration::minutes(30)),
        ];

        assert_eq!(take_code(&mut codes, "AAAAAAAA", now), Some(100));
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].code, "BBBBBBBB");
    }

    #[test]
    fn take_code_rejects_expired_and_used_codes() {
        let now = Utc::now();
        let mut codes = vec![
            auth_code("EXPIRED1", 300, now - ChronoDuration::seconds(1)),
            auth_code("USEDUSED", 400, now + ChronoDuration::minutes(30)),
        ];

        assert_eq!(take_code(&mut codes, "EXPIRED1", now), None);
        assert_eq!(take_code(&mut codes, "USEDUSED", now), Some(400));
        assert_eq!(take_code(&mut codes, "USEDUSED", now), None);
        assert!(codes.is_empty());
    }
}
