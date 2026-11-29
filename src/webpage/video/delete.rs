use crate::{
    database::video::Video,
    error::ServerError,
    webpage::{auth, with_transaction_value},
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

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let deleted = with_transaction_value(move |transaction| {
        let Some(video) = Video::by_id(request.id, transaction)? else {
            return Ok(false);
        };

        Ok(video.delete(transaction)? > 0)
    })
    .await?;

    if deleted {
        Ok(HttpResponse::Ok().finish())
    } else {
        Ok(HttpResponse::NotFound().finish())
    }
}
