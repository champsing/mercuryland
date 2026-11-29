use crate::{
    audit::{Actor, AuditRecord, Category},
    database::video::Video,
    error::ServerError,
    webpage::{auth, with_transaction_value_audited},
};
use actix_web::{HttpResponse, Responder, post, web};
use chrono::NaiveDate;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
    pub date: String,
    pub title: String,
    pub tags: Vec<String>,
    pub duration: String,
}

#[post("/api/video/update")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match NaiveDate::parse_from_str(&request.date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => return Ok(HttpResponse::BadRequest().finish()),
    };

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let video = with_transaction_value_audited(move |transaction| {
        let Some(original) = Video::by_id(request.id, transaction)? else {
            return Ok((None, Vec::new()));
        };
        let mut video = original.clone();

        video.date = date;
        video.title = request.title;
        video.tags = request.tags;
        video.duration = request.duration;

        if video.update(transaction)? == 0 {
            return Ok((None, Vec::new()));
        }

        let record = AuditRecord::new(Category::Video, actor, "video.update")
            .target("video", video.id)
            .before(&original)
            .after(&video)
            .source("web:/api/video/update");

        Ok((Some(video), vec![record]))
    })
    .await?;

    Ok(match video {
        Some(video) => HttpResponse::Ok().json(video),
        None => HttpResponse::NotFound().finish(),
    })
}
