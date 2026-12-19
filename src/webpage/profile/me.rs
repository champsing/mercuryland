use crate::{
    database::{link_cooldown, user::User},
    error::ServerError,
    webpage::{auth::extract_claims, with_transaction_value},
};
use actix_web::{HttpRequest, HttpResponse, Responder, get};
use chrono::{Duration as ChronoDuration, Utc};
use serde::Serialize;

/// The YouTube channel bound to the caller's Discord account.
#[derive(Debug, Serialize, PartialEq)]
pub struct YoutubeChannel {
    pub id: String,
    pub name: String,
}

/// `GET /v1/profile/me` response body.
#[derive(Debug, Serialize, PartialEq)]
pub struct ProfileResponse {
    /// Discord user ID as a string: it exceeds JavaScript's safe integer
    /// range, so it must never be serialized as a number.
    pub discord_id: String,
    pub coin: i64,
    pub display: String,
    pub youtube: Option<YoutubeChannel>,
    /// Seconds left in the binding cooldown, `null` when none is running or
    /// the account has never linked.
    pub link_cooldown_remaining_secs: Option<i64>,
}

/// Build the profile response from the caller's user row (if any) and the
/// remaining binding cooldown (if any).
///
/// A missing user row renders as an unlinked account: zero coin balance, no
/// display name and no bound channel. The cooldown is keyed by the Discord ID,
/// so it is reported even without a user row.
fn build_response(
    discord_id: u64,
    user: Option<&User>,
    cooldown_remaining: Option<ChronoDuration>,
) -> ProfileResponse {
    ProfileResponse {
        discord_id: discord_id.to_string(),
        coin: user.map_or(0, |user| user.coin),
        display: user.map_or_else(String::new, |user| user.display.clone()),
        youtube: user.map(|user| YoutubeChannel {
            id: user.youtube.clone(),
            name: user.display.clone(),
        }),
        link_cooldown_remaining_secs: cooldown_remaining.map(|remaining| remaining.num_seconds()),
    }
}

/// `GET /v1/profile/me`: the logged-in user's coin balance, bound YouTube
/// channel and remaining binding cooldown. Read-only, so no audit record.
#[get("/v1/profile/me")]
pub async fn handler(req: HttpRequest) -> Result<impl Responder, ServerError> {
    let Some(claims) = extract_claims(&req) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    let discord_id = claims.discord_id;
    let response = with_transaction_value(move |transaction| {
        let user = User::by_discord(discord_id.to_string(), transaction)?;
        let cooldown = link_cooldown::last_linked_at(discord_id, transaction)?
            .and_then(|last| link_cooldown::cooldown_remaining(last, Utc::now()));
        Ok(build_response(discord_id, user.as_ref(), cooldown))
    })
    .await?;

    Ok(HttpResponse::Ok().json(response))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(discord: Option<u64>) -> User {
        User {
            id: 7,
            youtube: String::from("UC_test_channel"),
            discord,
            coin: 123,
            display: String::from("水星頻道"),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn builds_response_from_a_linked_user_row() {
        let response = build_response(
            2_799_128_311_044_255_024,
            Some(&user(Some(42))),
            Some(ChronoDuration::minutes(90)),
        );

        assert_eq!(
            response.discord_id, "2799128311044255024",
            "discord_id must be a string (beyond JS safe integers)"
        );
        assert_eq!(response.coin, 123);
        assert_eq!(response.display, "水星頻道");
        assert_eq!(
            response.youtube,
            Some(YoutubeChannel {
                id: String::from("UC_test_channel"),
                name: String::from("水星頻道"),
            })
        );
        assert_eq!(response.link_cooldown_remaining_secs, Some(5400));
    }

    #[test]
    fn missing_user_row_renders_as_unlinked() {
        let response = build_response(42, None, None);

        assert_eq!(response.discord_id, "42");
        assert_eq!(response.coin, 0);
        assert_eq!(response.display, "");
        assert_eq!(response.youtube, None);
        assert_eq!(response.link_cooldown_remaining_secs, None);
    }

    #[test]
    fn serializes_discord_id_as_a_string() {
        let response = build_response(2_799_128_311_044_255_024, None, None);
        let value = serde_json::to_value(&response).unwrap();
        assert!(value["discord_id"].is_string());
        assert_eq!(value["discord_id"], "2799128311044255024");
    }

    #[test]
    fn cooldown_is_reported_even_without_a_user_row() {
        let response = build_response(42, None, Some(ChronoDuration::seconds(1)));
        assert_eq!(response.link_cooldown_remaining_secs, Some(1));
    }
}
