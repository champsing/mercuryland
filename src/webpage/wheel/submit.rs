use crate::{
    database::{config::Config, penalty::Penalty},
    discord,
    error::ServerError,
    webpage::{auth, with_transaction_value},
};
use actix_web::{HttpResponse, Responder, post, web};
use chrono::FixedOffset;
use itertools::Itertools;
use serde::Deserialize;
use serenity::all::CreateMessage;
use std::iter::once;

#[derive(Debug, Clone, Deserialize)]
struct Request {
    token: String,
    penalties: Vec<(String, i32)>,
}

fn state_text(state: i32) -> &'static str {
    match state {
        0 => "未生效",
        1 => "未完成",
        _ => "未知",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_text_maps_known_states() {
        assert_eq!(state_text(0), "未生效");
        assert_eq!(state_text(1), "未完成");
    }

    #[test]
    fn state_text_falls_back_to_unknown() {
        assert_eq!(state_text(2), "未知");
        assert_eq!(state_text(-1), "未知");
        assert_eq!(state_text(i32::MAX), "未知");
    }
}

#[post("/api/wheel/submit")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    if request.penalties.iter().any(|p| p.1 != 0 && p.1 != 1) {
        // The state must be 未生效 or 未完成
        return Ok(HttpResponse::BadRequest().finish());
    }

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let now = chrono::Utc::now();
    let penalties = request.penalties.clone();

    // Insert every penalty in a single transaction/connection instead of one
    // pool checkout per row.
    let channel_penalty = with_transaction_value(move |transaction| {
        let Some(text) = Config::ChannelPenalty.get(transaction)? else {
            return Ok(None);
        };
        let Ok(channel) = text.parse::<u64>() else {
            return Ok(None);
        };

        let tz = FixedOffset::east_opt(8 * 3600).unwrap(); // UTC+8
        let date = now.with_timezone(&tz).date_naive();

        for (name, state) in &penalties {
            let history = if *state == 0 {
                vec![(0, date)]
            } else {
                vec![(0, date), (1, date)]
            };

            let mut penalty = Penalty {
                id: 0, // Placeholder, actual ID will be set by the database
                date,
                name: name.clone(),
                state: *state,
                history,
                detail: String::new(),
            };
            penalty.insert(transaction)?;
        }

        Ok(Some(channel))
    })
    .await?;

    let Some(channel_penalty) = channel_penalty else {
        return Ok(HttpResponse::ServiceUnavailable().finish());
    };

    let content = request
        .penalties
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {} [{}]", i, s.0, state_text(s.1)));

    let message = once(format!("<t:{}:D>", now.timestamp()))
        .chain(content)
        .join("\n");

    discord::Receiver::ChannelId(channel_penalty)
        .message(CreateMessage::new().content(message))
        .await?;

    Ok(HttpResponse::Ok().finish())
}
