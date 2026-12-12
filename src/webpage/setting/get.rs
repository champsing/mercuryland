use crate::database::config::Config;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value};
use actix_web::{HttpRequest, HttpResponse, Responder, get, web};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Query {
    pub id: i32,
}

#[get("/api/setting/config")]
pub async fn handler(
    req: HttpRequest,
    query: web::Query<Query>,
) -> Result<impl Responder, ServerError> {
    if !auth::extract_and_verify(&req) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let id = query.id;
    let value = with_transaction_value(move |transaction| {
        let config = match id {
            0 => Config::ChannelPenalty,
            1 => Config::ChannelCoin,
            2 => Config::ChannelVote,
            3 => Config::MessageVote,
            4 => Config::YoutubeChannelId,
            5 => Config::ChannelAnonymousEnvelope,
            _ => return Ok(None),
        };

        Ok(Some(config.get(transaction)?))
    })
    .await?;

    Ok(match value {
        Some(value) => HttpResponse::Ok().json(serde_json::json!({ "value": value })),
        None => HttpResponse::BadRequest().finish(),
    })
}
