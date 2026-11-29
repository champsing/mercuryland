use crate::database::config::Config;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value};
use actix_web::{HttpRequest, HttpResponse, Responder, post, web};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub id: i32,
    pub value: String,
}

#[post("/api/setting/config")]
pub async fn handler(
    req: HttpRequest,
    request: web::Json<Request>,
) -> Result<impl Responder, ServerError> {
    if !auth::extract_and_verify(&req) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let id = request.id;
    let value = request.value.clone();

    let updated = with_transaction_value(move |transaction| {
        let config = match id {
            0 => Config::ChannelPenalty,
            1 => Config::ChannelCoin,
            2 => Config::ChannelVote,
            3 => Config::MessageVote,
            4 => Config::YoutubeChannelId,
            _ => return Ok(false),
        };

        config.set(value, transaction)?;
        Ok(true)
    })
    .await?;

    if updated {
        Ok(HttpResponse::Ok().finish())
    } else {
        Ok(HttpResponse::BadRequest().finish())
    }
}
