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

    if !auth::verify(&request.token) {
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

    let video = with_transaction_value_audited(move |transaction| {
        if Video::by_link(&video.link, transaction)?.is_some() {
            return Ok((None, Vec::new()));
        }

        video.insert(transaction)?;

        let record = AuditRecord::new(Category::Video, actor, "video.insert")
            .target("video", video.id)
            .after(&video)
            .source("web:/api/video/insert");

        Ok((Some(video), vec![record]))
    })
    .await?;

    Ok(match video {
        Some(video) => HttpResponse::Ok().json(video),
        None => HttpResponse::Conflict().finish(),
    })
}
