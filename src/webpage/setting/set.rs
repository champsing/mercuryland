use crate::audit::{Actor, AuditRecord, Category};
use crate::database::config::Config;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};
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

    let actor = auth::extract_claims(&req)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let updated = with_transaction_value_audited(move |transaction| {
        let config = match id {
            0 => Config::ChannelPenalty,
            1 => Config::ChannelCoin,
            2 => Config::ChannelVote,
            3 => Config::MessageVote,
            4 => Config::YoutubeChannelId,
            5 => Config::ChannelAnonymousEnvelope,
            _ => return Ok((false, Vec::new())),
        };

        let before = config.get(transaction)?;
        config.set(value.clone(), transaction)?;

        let record = AuditRecord::new(Category::Setting, actor, "setting.config_set")
            .target("config", config.key())
            .before_opt(before.as_ref())
            .after(&value)
            .source("web:/api/setting/config");

        Ok((true, vec![record]))
    })
    .await?;

    if updated {
        Ok(HttpResponse::Ok().finish())
    } else {
        Ok(HttpResponse::BadRequest().finish())
    }
}
