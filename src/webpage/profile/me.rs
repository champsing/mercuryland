use crate::{
    database::{link_cooldown, user::User},
    error::ServerError,
    webpage::{auth::extract_claims, with_transaction_value},
};
use actix_web::{HttpRequest, HttpResponse, Responder, get};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::Serialize;

/// A channel is considered a sponsor/member if the listener saw it chat as a
/// sponsor within this many days. YouTube memberships are monthly, so a
/// stale `sponsor_seen_at` no longer renders the badge or sponsor pricing.
const SPONSOR_SEEN_WINDOW_DAYS: i64 = 30;

/// The YouTube channel bound to the caller's Discord account.
#[derive(Debug, Serialize, PartialEq)]
pub struct YoutubeChannel {
    pub id: String,
    pub name: String,
    /// Channel avatar URL, captured at bind time or by the live-chat listener.
    /// `null` for bindings that predate this field (backfilled on next chat).
    pub thumbnail_url: Option<String>,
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
    /// Whether the bound channel is a current YouTube channel member/sponsor
    /// (last seen as a sponsor within [`SPONSOR_SEEN_WINDOW_DAYS`]).
    pub sponsor: bool,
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
    now: DateTime<Utc>,
) -> ProfileResponse {
    let sponsor = user
        .and_then(|user| user.sponsor_seen_at)
        .is_some_and(|seen_at| now - seen_at <= ChronoDuration::days(SPONSOR_SEEN_WINDOW_DAYS));

    ProfileResponse {
        discord_id: discord_id.to_string(),
        coin: user.map_or(0, |user| user.coin),
        display: user.map_or_else(String::new, |user| user.display.clone()),
        youtube: user.map(|user| YoutubeChannel {
            id: user.youtube.clone(),
            name: user.display.clone(),
            thumbnail_url: user.youtube_thumbnail.clone(),
        }),
        link_cooldown_remaining_secs: cooldown_remaining.map(|remaining| remaining.num_seconds()),
        sponsor,
    }
}

/// `GET /v1/profile/me`: the logged-in user's coin balance, bound YouTube
/// channel, remaining binding cooldown and member/sponsor status. Read-only,
/// so no audit record.
#[get("/v1/profile/me")]
pub async fn handler(req: HttpRequest) -> Result<impl Responder, ServerError> {
    let Some(claims) = extract_claims(&req) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    let discord_id = claims.discord_id;
    let response = with_transaction_value(move |transaction| {
        let now = Utc::now();
        let user = User::by_discord(discord_id.to_string(), transaction)?;
        let cooldown = link_cooldown::last_linked_at(discord_id, transaction)?
            .and_then(|last| link_cooldown::cooldown_remaining(last, now));
        Ok(build_response(discord_id, user.as_ref(), cooldown, now))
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
            youtube_thumbnail: Some(String::from("https://example.com/avatar.jpg")),
            sponsor_seen_at: None,
        }
    }

    #[test]
    fn builds_response_from_a_linked_user_row() {
        let response = build_response(
            2_799_128_311_044_255_024,
            Some(&user(Some(42))),
            Some(ChronoDuration::minutes(90)),
            Utc::now(),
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
                thumbnail_url: Some(String::from("https://example.com/avatar.jpg")),
            })
        );
        assert_eq!(response.link_cooldown_remaining_secs, Some(5400));
        assert!(!response.sponsor);
    }

    #[test]
    fn missing_user_row_renders_as_unlinked() {
        let response = build_response(42, None, None, Utc::now());

        assert_eq!(response.discord_id, "42");
        assert_eq!(response.coin, 0);
        assert_eq!(response.display, "");
        assert_eq!(response.youtube, None);
        assert_eq!(response.link_cooldown_remaining_secs, None);
        assert!(!response.sponsor);
    }

    #[test]
    fn serializes_discord_id_as_a_string() {
        let response = build_response(2_799_128_311_044_255_024, None, None, Utc::now());
        let value = serde_json::to_value(&response).unwrap();
        assert!(value["discord_id"].is_string());
        assert_eq!(value["discord_id"], "2799128311044255024");
    }

    #[test]
    fn cooldown_is_reported_even_without_a_user_row() {
        let response = build_response(42, None, Some(ChronoDuration::seconds(1)), Utc::now());
        assert_eq!(response.link_cooldown_remaining_secs, Some(1));
    }

    #[test]
    fn sponsor_is_true_within_the_window() {
        let now = Utc::now();
        let mut user = user(Some(42));
        user.sponsor_seen_at = Some(now - ChronoDuration::days(5));

        let response = build_response(42, Some(&user), None, now);
        assert!(response.sponsor);
    }

    #[test]
    fn sponsor_is_false_when_seen_too_long_ago() {
        let now = Utc::now();
        let mut user = user(Some(42));
        user.sponsor_seen_at = Some(now - ChronoDuration::days(31));

        let response = build_response(42, Some(&user), None, now);
        assert!(!response.sponsor);
    }

    #[test]
    fn sponsor_is_false_when_never_seen() {
        let response = build_response(42, Some(&user(Some(42))), None, Utc::now());
        assert!(!response.sponsor);
    }
}
