pub mod google;
pub mod login;
pub mod logout;
pub mod tick;

use actix_web::HttpRequest;
use hmac::{Hmac, Mac};
use jwt::{Header, Token, VerifyWithKey};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    clone::Clone,
    collections::HashMap,
    sync::{LazyLock, RwLock},
    time::{SystemTime, UNIX_EPOCH},
};

static PRIVATE_KEY: LazyLock<Hmac<Sha256>> = LazyLock::new(|| {
    let mut rng = rand::thread_rng();
    let mut bytes = [0_u8; 32];
    rng.fill_bytes(&mut bytes);
    Hmac::new_from_slice(&bytes).expect("fail to generate HMAC key.")
});

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    iat: u64,
    exp: u64,
    pub discord_id: u64,
}

/// Revoked (but not yet expired) token strings, keyed by the token itself and
/// mapped to its expiry so expired entries can be pruned.
static REVOKED: LazyLock<RwLock<HashMap<String, u64>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn now_secs() -> Option<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_secs())
}

/// Verify a token's signature and time window and return its claims.
///
/// Returns `None` for malformed tokens, tokens outside `iat < now < exp`, and
/// tokens that have been revoked.
pub fn claims_from_token(raw: &str) -> Option<Claims> {
    let now = now_secs()?;
    let token: Token<Header, Claims, _> = raw.verify_with_key(&*PRIVATE_KEY).ok()?;
    let claims = token.claims().clone();

    if !(claims.iat < now && claims.exp > now) {
        return None;
    }

    let revoked = REVOKED.read().unwrap_or_else(|err| err.into_inner());
    if revoked.contains_key(raw) {
        return None;
    }

    Some(claims)
}

/// Verify a token. Returns `true` when the signature, time window, and
/// revocation state all allow it.
pub fn verify(token: &str) -> bool {
    claims_from_token(token).is_some()
}

/// Extract a Bearer token from the `Authorization` header and return its claims.
pub fn extract_claims(req: &HttpRequest) -> Option<Claims> {
    req.headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(claims_from_token)
}

/// Extracts a Bearer token from the `Authorization` header and verifies it.
/// Returns `true` if the header is present, well-formed, and the token is valid.
pub fn extract_and_verify(req: &HttpRequest) -> bool {
    extract_claims(req).is_some()
}

/// Revoke `token` until its `exp`, pruning entries that already expired.
pub fn revoke(token: &str, exp: u64) {
    let now = now_secs().unwrap_or(0);
    let mut revoked = REVOKED.write().unwrap_or_else(|err| err.into_inner());
    revoked.retain(|_, expiry| *expiry > now);
    revoked.insert(token.to_string(), exp);
}

#[cfg(test)]
mod tests {
    use super::*;
    use jwt::SignWithKey;

    fn now() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("Can't get time")
            .as_secs()
    }

    #[test]
    fn verify_accepts_valid_window() {
        let now = now();

        let valid_claims = Claims {
            iat: now.saturating_sub(10),
            exp: now + 3600,
            discord_id: 1,
        };
        let not_yet_claims = Claims {
            iat: now + 10,
            exp: now + 3600,
            discord_id: 2,
        };
        let expired_claims = Claims {
            iat: now.saturating_sub(3600),
            exp: now.saturating_sub(10),
            discord_id: 3,
        };

        let valid_token = valid_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let not_yet_token = not_yet_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let expired_token = expired_claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(verify(&valid_token));
        assert!(!verify(&not_yet_token));
        assert!(!verify(&expired_token));
    }

    #[test]
    fn claims_from_token_round_trips_identity() {
        let now = now();
        let claims = Claims {
            iat: now.saturating_sub(10),
            exp: now + 3600,
            discord_id: 987_654_321,
        };
        let token = claims.clone().sign_with_key(&*PRIVATE_KEY).unwrap();

        let decoded = claims_from_token(&token).expect("valid token should decode");
        assert_eq!(decoded.discord_id, 987_654_321);
        assert_eq!(decoded.iat, claims.iat);
        assert_eq!(decoded.exp, claims.exp);
    }

    #[test]
    fn claims_from_token_rejects_revoked_token() {
        let now = now();
        let claims = Claims {
            iat: now.saturating_sub(10),
            exp: now + 4321,
            discord_id: 111_222_333,
        };
        let token = claims.clone().sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(claims_from_token(&token).is_some());
        revoke(&token, claims.exp);
        assert!(claims_from_token(&token).is_none());
        assert!(!verify(&token));
    }

    #[test]
    fn verify_rejects_invalid_token() {
        assert!(!verify("invalid"));
    }
}
