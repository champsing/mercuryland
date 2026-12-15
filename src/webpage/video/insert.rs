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
    pub date: String,
    pub link: String,
    pub title: String,
    pub tags: Vec<String>,
    pub duration: String,
}

#[post("/api/video/insert")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match NaiveDate::parse_from_str(&request.date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => return Ok(HttpResponse::BadRequest().finish()),
    };

    let mut video = Video {
        id: 0,
        date,
        link: request.link,
        title: request.title,
        tags: request.tags,
        duration: request.duration,
    };

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let video = match with_transaction_value_audited(move |transaction| {
        video.insert(transaction)?;

        let record = AuditRecord::new(Category::Video, actor, "video.insert")
            .target("video", video.id)
            .after(&video)
            .source("web:/api/video/insert");

        Ok((video, vec![record]))
    })
    .await
    {
        // `Video::insert` raises this after the unique index on `video.link`
        // rejects the row, so nothing was committed and nothing was audited.
        Err(ServerError::Conflict(_)) => return Ok(HttpResponse::Conflict().finish()),
        result => result?,
    };

    Ok(HttpResponse::Ok().json(video))
}
