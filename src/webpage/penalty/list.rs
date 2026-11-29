use crate::{database::penalty::Penalty, error::ServerError, webpage::with_transaction_value};
use actix_web::{HttpResponse, Responder, get, web};
use serde::Deserialize;

/// Upper bound for an explicit page size, so one request cannot pull the
/// whole archive forever.
const MAX_PAGE_SIZE: u64 = 1000;

#[derive(Debug, Deserialize)]
pub struct Query {
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

#[get("/api/penalty/list")]
pub async fn handler(query: web::Query<Query>) -> Result<impl Responder, ServerError> {
    let limit = query.limit.map(|limit| limit.clamp(1, MAX_PAGE_SIZE));
    let offset = query.offset.unwrap_or(0);

    let (penalties, total) = with_transaction_value(move |transaction| {
        Ok((
            Penalty::all(transaction, limit, offset)?,
            Penalty::count(transaction)?,
        ))
    })
    .await?;

    Ok(HttpResponse::Ok()
        .insert_header(("X-Total-Count", total.to_string()))
        .json(penalties))
}
