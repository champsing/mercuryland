use crate::{
    database::{coin_transaction::CoinTransaction, user::User},
    error::ServerError,
    webpage::{auth::extract_claims, with_transaction_value},
};
use actix_web::{HttpRequest, HttpResponse, Responder, get, web};
use chrono::SecondsFormat;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Default page size when `limit` is omitted.
const DEFAULT_LIMIT: u64 = 20;
/// Upper bound for an explicit page size, so one request cannot pull the
/// whole ledger.
const MAX_LIMIT: u64 = 100;

#[derive(Debug, Deserialize)]
pub struct Query {
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

/// Resolve the page parameters: `limit` defaults to 20 and is clamped to
/// 1..=100, `offset` defaults to 0.
fn resolve_page(limit: Option<u64>, offset: Option<u64>) -> (usize, usize) {
    let limit = limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = offset.unwrap_or(0);
    (limit as usize, offset as usize)
}

/// Parse a ledger row's `extra` TEXT into a JSON value.
///
/// `None` stays `None`, and a string that is not valid JSON also becomes
/// `None` instead of failing the whole request.
fn parse_extra(extra: Option<&str>) -> Option<Value> {
    extra.and_then(|text| serde_json::from_str(text).ok())
}

/// One `coin_transaction` row in API shape.
#[derive(Debug, Serialize, PartialEq)]
pub struct TransactionResponse {
    pub id: i64,
    pub action: String,
    pub amount: i64,
    pub balance: i64,
    pub source: String,
    pub extra: Option<Value>,
    pub created_at: String,
}

/// Convert one ledger row into its API shape: `extra` is parsed leniently and
/// `created_at` renders as whole-second RFC 3339 (`2026-12-19T19:00:00Z`).
fn to_response(row: &CoinTransaction) -> TransactionResponse {
    TransactionResponse {
        id: row.id,
        action: row.action.clone(),
        amount: row.amount,
        balance: row.balance,
        source: row.source.clone(),
        extra: parse_extra(row.extra.as_deref()),
        created_at: row.created_at.to_rfc3339_opts(SecondsFormat::Secs, true),
    }
}

/// `GET /v1/profile/transactions`: the logged-in user's coin ledger, newest
/// first, paginated. Read-only, so no audit record.
#[get("/v1/profile/transactions")]
pub async fn handler(
    req: HttpRequest,
    query: web::Query<Query>,
) -> Result<impl Responder, ServerError> {
    let Some(claims) = extract_claims(&req) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    let discord_id = claims.discord_id;
    let (limit, offset) = resolve_page(query.limit, query.offset);

    let (rows, total) = with_transaction_value(move |transaction| {
        match User::by_discord(discord_id.to_string(), transaction)? {
            Some(user) => {
                let (rows, total) = CoinTransaction::by_user(user.id, limit, offset, transaction)?;
                Ok((rows.iter().map(to_response).collect::<Vec<_>>(), total))
            }
            None => Ok((Vec::new(), 0)),
        }
    })
    .await?;

    Ok(HttpResponse::Ok()
        .insert_header(("X-Total-Count", total.to_string()))
        .json(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, TimeZone, Timelike, Utc};

    fn row(extra: Option<&str>, created_at: DateTime<Utc>) -> CoinTransaction {
        CoinTransaction {
            id: 12,
            user_id: 1,
            action: String::from("earn"),
            amount: 2,
            balance: 124,
            source: String::from("youtube:live_chat"),
            extra: extra.map(str::to_string),
            created_at,
        }
    }

    fn at(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 19, hour, 0, 0).unwrap()
    }

    #[test]
    fn resolve_page_defaults_and_clamps() {
        assert_eq!(resolve_page(None, None), (20, 0), "defaults: 20 and 0");
        assert_eq!(resolve_page(Some(0), None), (1, 0), "limit 0 clamps to 1");
        assert_eq!(
            resolve_page(Some(500), None),
            (100, 0),
            "limit clamps to 100"
        );
        assert_eq!(resolve_page(Some(50), Some(7)), (50, 7));
        assert_eq!(resolve_page(None, Some(120)), (20, 120));
    }

    #[test]
    fn parse_extra_accepts_valid_json_including_null() {
        assert_eq!(
            parse_extra(Some(r#"{"is_sponsor":true}"#)),
            Some(serde_json::json!({ "is_sponsor": true }))
        );
        assert_eq!(parse_extra(Some("null")), Some(Value::Null));
        assert_eq!(parse_extra(Some("[]")), Some(serde_json::json!([])));
    }

    #[test]
    fn parse_extra_falls_back_to_null_on_bad_input() {
        assert_eq!(parse_extra(Some("not json")), None);
        assert_eq!(parse_extra(Some("{ truncated")), None);
        assert_eq!(parse_extra(None), None);
    }

    #[test]
    fn to_response_maps_one_row() {
        let response = to_response(&row(Some(r#"{"is_sponsor":true}"#), at(19)));

        assert_eq!(response.id, 12);
        assert_eq!(response.action, "earn");
        assert_eq!(response.amount, 2);
        assert_eq!(response.balance, 124);
        assert_eq!(response.source, "youtube:live_chat");
        assert_eq!(
            response.extra,
            Some(serde_json::json!({ "is_sponsor": true }))
        );
        assert_eq!(response.created_at, "2026-12-19T19:00:00Z");
    }

    #[test]
    fn to_response_drops_fractional_seconds_and_bad_extra() {
        let created = at(19).with_nanosecond(123_456_789).unwrap();
        let response = to_response(&row(Some("{ truncated"), created));

        assert_eq!(
            response.extra, None,
            "a bad extra string must become null, not fail the request"
        );
        assert_eq!(response.created_at, "2026-12-19T19:00:00Z");
    }
}
