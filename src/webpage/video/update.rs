use crate::{
    database::video::Video,
    error::ServerError,
    webpage::{auth, with_transaction_value},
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

    let video = with_transaction_value(move |transaction| {
        let Some(mut video) = Video::by_id(request.id, transaction)? else {
            return Ok(None);
        };

        video.date = date;
        video.title = request.title;
        video.tags = request.tags;
        video.duration = request.duration;

        if video.update(transaction)? == 0 {
            return Ok(None);
        }

        Ok(Some(video))
    })
    .await?;

    Ok(match video {
        Some(video) => HttpResponse::Ok().json(video),
        None => HttpResponse::NotFound().finish(),
    })
}
