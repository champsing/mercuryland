use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value};

enum UpdateOutcome {
    Updated,
    BadRequest,
    NotFound,
}
use actix_web::{HttpResponse, Responder, post, web};
use chrono::NaiveDate;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
    pub history: Vec<(i32, NaiveDate)>,
}

#[post("/api/penalty/history/update")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let outcome = with_transaction_value(move |transaction| {
        let Some(mut penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok(UpdateOutcome::NotFound);
        };

        // Validate history: must be sorted by date
        if !request.history.is_empty() {
            for i in 1..request.history.len() {
                if request.history[i - 1].1 > request.history[i].1 {
                    return Ok(UpdateOutcome::BadRequest);
                }
            }
        }

        // Validate that the first history item matches the penalty date
        if let Some((_, first_date)) = request.history.first() {
            if *first_date != penalty.date {
                return Ok(UpdateOutcome::BadRequest);
            }
        }

        penalty.history = request.history;

        if penalty.update_history(transaction)? == 0 {
            return Ok(UpdateOutcome::NotFound);
        }

        Ok(UpdateOutcome::Updated)
    })
    .await?;

    Ok(match outcome {
        UpdateOutcome::Updated => HttpResponse::Ok().json(serde_json::json!({ "success": true })),
        UpdateOutcome::BadRequest => HttpResponse::BadRequest().finish(),
        UpdateOutcome::NotFound => HttpResponse::NotFound().finish(),
    })
}
