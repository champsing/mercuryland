use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value};
use actix_web::{HttpResponse, Responder, post, web};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
    pub detail: String,
}

#[post("/api/penalty/detail/update")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let updated = with_transaction_value(move |transaction| {
        let Some(mut penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok(false);
        };

        penalty.detail = request.detail;

        Ok(penalty.update_detail(transaction)? > 0)
    })
    .await?;

    if updated {
        Ok(HttpResponse::Ok().json(serde_json::json!({ "success": true })))
    } else {
        Ok(HttpResponse::NotFound().finish())
    }
}
