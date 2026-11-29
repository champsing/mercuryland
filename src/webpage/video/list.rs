use crate::{database::video::Video, error::ServerError, webpage::with_transaction_value};
use actix_web::{HttpResponse, Responder, get};

#[get("/api/video/list")]
pub async fn handler() -> Result<impl Responder, ServerError> {
    let videos = with_transaction_value(Video::all).await?;

    Ok(HttpResponse::Ok().json(videos))
}
