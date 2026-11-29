use crate::{database::user::User, error::ServerError, webpage::with_transaction_value};
use actix_web::{HttpResponse, Responder, get};

#[get("/api/leaderboard")]
pub async fn handler() -> Result<impl Responder, ServerError> {
    let export = with_transaction_value(User::all).await?;

    Ok(HttpResponse::Ok().json(export))
}
