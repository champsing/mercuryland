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
    /// Corrected YouTube video code. Optional so older clients keep working.
    #[serde(default)]
    pub link: Option<String>,
}

/// How an update attempt ended, so each case maps to its own status code.
enum Outcome {
    Updated(Video),
    NotFound,
    LinkTaken,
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

    let link = request
        .link
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let outcome = with_transaction_value_audited(move |transaction| {
        let Some(original) = Video::by_id(request.id, transaction)? else {
            return Ok((Outcome::NotFound, Vec::new()));
        };
        let mut video = original.clone();

        if let Some(link) = link {
            if link != original.link {
                // The link column is unique, so a code already used by another
                // row is a conflict rather than a SQLite error surfacing as 500.
                if Video::by_link(&link, transaction)?.is_some() {
                    return Ok((Outcome::LinkTaken, Vec::new()));
                }

                video.link = link;
            }
        }

        video.date = date;
        video.title = request.title;
        video.tags = request.tags;
        video.duration = request.duration;

        if video.update(transaction)? == 0 {
            return Ok((Outcome::NotFound, Vec::new()));
        }

        let record = AuditRecord::new(Category::Video, actor, "video.update")
            .target("video", video.id)
            .before(&original)
            .after(&video)
            .source("web:/api/video/update");

        Ok((Outcome::Updated(video), vec![record]))
    })
    .await?;

    Ok(match outcome {
        Outcome::Updated(video) => HttpResponse::Ok().json(video),
        Outcome::NotFound => HttpResponse::NotFound().finish(),
        Outcome::LinkTaken => HttpResponse::Conflict().finish(),
    })
}
