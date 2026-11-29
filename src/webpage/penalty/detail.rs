use crate::{database::penalty::Penalty, error::ServerError, webpage::with_transaction_value};
use actix_web::{HttpResponse, Responder, get, web};

#[get("/api/penalty/detail/{id}")]
pub async fn handler(path: web::Path<i64>) -> Result<impl Responder, ServerError> {
    let id = path.into_inner();

    let penalty =
        with_transaction_value(move |transaction| Penalty::by_id(id, transaction)).await?;

    Ok(match penalty {
        Some(penalty) => HttpResponse::Ok().json(penalty),
        None => HttpResponse::NotFound().finish(),
    })
}
