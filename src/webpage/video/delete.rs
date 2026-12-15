use crate::{
    audit::{Actor, AuditRecord, Category},
    database::video::Video,
    error::ServerError,
    webpage::{auth, with_transaction_value_audited},
};
use actix_web::{HttpResponse, Responder, post, web};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
}

#[post("/api/video/delete")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let deleted = with_transaction_value_audited(move |transaction| {
        let Some(video) = Video::by_id(request.id, transaction)? else {
            return Ok((false, Vec::new()));
        };

        if video.delete(transaction)? == 0 {
            return Ok((false, Vec::new()));
        }

        let record = AuditRecord::new(Category::Video, actor, "video.delete")
            .target("video", video.id)
            .before(&video)
            .source("web:/api/video/delete");

        Ok((true, vec![record]))
    })
    .await?;

    if deleted {
        Ok(HttpResponse::Ok().finish())
    } else {
        Ok(HttpResponse::NotFound().finish())
    }
}
