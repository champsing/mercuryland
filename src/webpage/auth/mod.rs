pub mod discord_oauth;
pub mod google;
pub mod link;
pub mod login;
pub mod logout;
pub mod profile;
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

/// Login session length in seconds: every freshly signed JWT sets
/// `exp = iat + SESSION_DURATION_SECS`.
pub const SESSION_DURATION_SECS: u64 = 86_400;

/// A YouTube channel connected to the Discord account, captured from the
/// Discord `connections` endpoint at login time.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct YoutubeConnection {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    iat: u64,
    exp: u64,
    pub discord_id: u64,
    #[serde(default)]
    pub admin: bool,
    /// Discord display name at login time (empty for legacy tokens).
    #[serde(default)]
    pub username: String,
    /// Discord avatar hash at login time; `None` when the account uses the
    /// default avatar or the token predates the field.
    #[serde(default)]
    pub avatar: Option<String>,
    /// The first non-revoked YouTube connection on the Discord account at
    /// login time, if any.
    #[serde(default)]
    pub youtube: Option<YoutubeConnection>,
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
/// Returns `None` for malformed tokens, tokens outside `iat <= now < exp`, and
/// tokens that have been revoked. `iat == now` is accepted: the Discord OAuth
/// callback redirects to the frontend, which ticks the freshly signed token
/// right away — often within the same second it was issued.
pub fn claims_from_token(raw: &str) -> Option<Claims> {
    let now = now_secs()?;
    let token: Token<Header, Claims, _> = raw.verify_with_key(&*PRIVATE_KEY).ok()?;
    let claims = token.claims().clone();

    if !(claims.iat <= now && claims.exp > now) {
        return None;
    }

    let revoked = REVOKED.read().unwrap_or_else(|err| err.into_inner());
    if revoked.contains_key(raw) {
        return None;
    }

    Some(claims)
}

/// Verify an admin token. Returns `true` only when the token is valid and its
/// `admin` claim is set.
pub fn verify_admin(token: &str) -> bool {
    claims_from_token(token).is_some_and(|claims| claims.admin)
}

/// Extract a Bearer token from the `Authorization` header and return its
/// claims when the token is valid. Unlike [`extract_admin_claims`], any valid
/// logged-in token is accepted (the `admin` claim is not required).
pub fn extract_claims(req: &HttpRequest) -> Option<Claims> {
    claims_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|value| value.to_str().ok()),
    )
}

/// Extract a Bearer token from the `Authorization` header and return its claims
/// only when the token is valid and carries the `admin` claim.
pub fn extract_admin_claims(req: &HttpRequest) -> Option<Claims> {
    admin_claims_from_header(
        req.headers()
            .get("Authorization")
            .and_then(|v| v.to_str().ok()),
    )
}

fn claims_from_header(header: Option<&str>) -> Option<Claims> {
    header
        .and_then(|value| value.strip_prefix("Bearer "))
        .and_then(claims_from_token)
}

fn admin_claims_from_header(header: Option<&str>) -> Option<Claims> {
    claims_from_header(header).filter(|claims| claims.admin)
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

    /// Claims inside the valid time window, without the personalization
    /// fields (they default to empty/`None` like legacy tokens).
    fn base_claims(discord_id: u64, admin: bool) -> Claims {
        let now = now();
        Claims {
            iat: now.saturating_sub(10),
            exp: now + 3600,
            discord_id,
            admin,
            username: String::new(),
            avatar: None,
            youtube: None,
        }
    }

    #[test]
    fn verify_accepts_valid_window() {
        let now = now();

        let valid_claims = Claims {
            iat: now.saturating_sub(10),
            exp: now + 3600,
            ..base_claims(1, true)
        };
        let not_yet_claims = Claims {
            iat: now + 10,
            ..base_claims(2, true)
        };
        let expired_claims = Claims {
            iat: now.saturating_sub(3600),
            exp: now.saturating_sub(10),
            ..base_claims(3, true)
        };

        let valid_token = valid_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let not_yet_token = not_yet_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let expired_token = expired_claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(claims_from_token(&valid_token).is_some());
        assert!(claims_from_token(&not_yet_token).is_none());
        assert!(claims_from_token(&expired_token).is_none());
        assert!(verify_admin(&valid_token));
        assert!(!verify_admin(&not_yet_token));
        assert!(!verify_admin(&expired_token));
    }

    #[test]
    fn claims_from_token_round_trips_identity() {
        let now = now();
        let claims = Claims {
            iat: now.saturating_sub(10),
            exp: now + 3600,
            ..base_claims(987_654_321, true)
        };
        let token = claims.clone().sign_with_key(&*PRIVATE_KEY).unwrap();

        let decoded = claims_from_token(&token).expect("valid token should decode");
        assert_eq!(decoded.discord_id, 987_654_321);
        assert_eq!(decoded.iat, claims.iat);
        assert_eq!(decoded.exp, claims.exp);
        assert!(decoded.admin);
    }

    /// A token issued in the current second must be accepted: the Discord
    /// OAuth callback redirects to the frontend, which ticks the fresh token
    /// right away, often within the same second it was signed. (`iat` in the
    /// future, e.g. now + 10, is still rejected by
    /// `verify_accepts_valid_window`.)
    #[test]
    fn verify_accepts_token_issued_this_second() {
        let now = now();
        let claims = Claims {
            iat: now,
            exp: now + 3600,
            ..base_claims(4, true)
        };
        let token = claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        let decoded = claims_from_token(&token).expect("token with iat == now should be accepted");
        assert_eq!(decoded.iat, now);
        assert!(verify_admin(&token));
    }

    #[test]
    fn claims_from_token_round_trips_personalization() {
        let claims = base_claims(555_000_111, true);
        let claims = Claims {
            username: "惡靈Oreki".to_string(),
            avatar: Some("a_very_long_hash".to_string()),
            youtube: Some(YoutubeConnection {
                id: "UC_personalization".to_string(),
                name: "水星頻道".to_string(),
            }),
            ..claims
        };
        let token = claims.clone().sign_with_key(&*PRIVATE_KEY).unwrap();

        let decoded = claims_from_token(&token).expect("valid token should decode");
        assert_eq!(decoded.username, "惡靈Oreki");
        assert_eq!(decoded.avatar.as_deref(), Some("a_very_long_hash"));
        assert_eq!(
            decoded.youtube,
            Some(YoutubeConnection {
                id: "UC_personalization".to_string(),
                name: "水星頻道".to_string(),
            })
        );
    }

    #[test]
    fn legacy_token_without_new_fields_defaults_to_empty() {
        let legacy: Claims = serde_json::from_str(r#"{"iat":1,"exp":2,"discord_id":3}"#).unwrap();
        assert!(!legacy.admin);
        assert_eq!(legacy.username, "");
        assert_eq!(legacy.avatar, None);
        assert_eq!(legacy.youtube, None);
    }

    #[test]
    fn claims_from_token_rejects_revoked_token() {
        let claims = Claims {
            exp: now() + 4321,
            ..base_claims(111_222_333, true)
        };
        let token = claims.clone().sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(claims_from_token(&token).is_some());
        revoke(&token, claims.exp);
        assert!(claims_from_token(&token).is_none());
    }

    #[test]
    fn verify_admin_rejects_invalid_token() {
        assert!(!verify_admin("invalid"));
    }

    #[test]
    fn verify_admin_rejects_non_admin_token() {
        let claims = base_claims(42, false);
        let token = claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(claims_from_token(&token).is_some());
        assert!(!verify_admin(&token));
    }

    #[test]
    fn extract_admin_claims_requires_bearer_and_admin_claim() {
        let admin_claims = base_claims(7, true);
        let user_claims = Claims {
            admin: false,
            discord_id: 8,
            ..admin_claims.clone()
        };
        let admin_token = admin_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let user_token = user_claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        assert!(admin_claims_from_header(Some("Bearer nope")).is_none());
        assert!(admin_claims_from_header(Some(&admin_token)).is_none());
        assert!(
            admin_claims_from_header(Some(&format!("Bearer {admin_token}")))
                .expect("admin token should pass")
                .admin
        );
        assert!(admin_claims_from_header(Some(&format!("Bearer {user_token}"))).is_none());
    }

    #[test]
    fn extract_claims_accepts_any_valid_token() {
        let admin_claims = base_claims(9, true);
        let user_claims = Claims {
            admin: false,
            discord_id: 10,
            ..admin_claims.clone()
        };
        let admin_token = admin_claims.sign_with_key(&*PRIVATE_KEY).unwrap();
        let user_token = user_claims.sign_with_key(&*PRIVATE_KEY).unwrap();

        let admin = claims_from_header(Some(&format!("Bearer {admin_token}")))
            .expect("admin token should pass");
        assert_eq!(admin.discord_id, 9);
        let user = claims_from_header(Some(&format!("Bearer {user_token}")))
            .expect("non-admin token should also pass");
        assert_eq!(user.discord_id, 10);

        assert!(claims_from_header(Some("Bearer nope")).is_none());
        assert!(claims_from_header(Some(&admin_token)).is_none());
        assert!(claims_from_header(None).is_none());
    }
}
