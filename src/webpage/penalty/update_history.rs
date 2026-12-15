use crate::audit::{Actor, AuditRecord, Category};
use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};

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

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let outcome = with_transaction_value_audited(move |transaction| {
        let Some(mut penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok((UpdateOutcome::NotFound, Vec::new()));
        };
        let original = penalty.clone();

        // Validate history: must be sorted by date
        if !request.history.is_empty() {
            for i in 1..request.history.len() {
                if request.history[i - 1].1 > request.history[i].1 {
                    return Ok((UpdateOutcome::BadRequest, Vec::new()));
                }
            }
        }

        // Validate that the first history item matches the penalty date
        if let Some((_, first_date)) = request.history.first() {
            if *first_date != penalty.date {
                return Ok((UpdateOutcome::BadRequest, Vec::new()));
            }
        }

        penalty.history = request.history;

        if penalty.update_history(transaction)? == 0 {
            return Ok((UpdateOutcome::NotFound, Vec::new()));
        }

        let record = AuditRecord::new(Category::Penalty, actor, "penalty.update_history")
            .target("penalty", penalty.id)
            .before(&original)
            .after(&penalty)
            .source("web:/api/penalty/history/update");

        Ok((UpdateOutcome::Updated, vec![record]))
    })
    .await?;

    Ok(match outcome {
        UpdateOutcome::Updated => HttpResponse::Ok().json(serde_json::json!({ "success": true })),
        UpdateOutcome::BadRequest => HttpResponse::BadRequest().finish(),
        UpdateOutcome::NotFound => HttpResponse::NotFound().finish(),
    })
}
