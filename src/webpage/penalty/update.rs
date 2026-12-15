use crate::audit::{Actor, AuditRecord, Category};
use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};
use actix_web::{HttpResponse, Responder, post, web};
use chrono::{NaiveDate, Utc};
use serde::Deserialize;

// TODO: support updating history in a different endpoint
#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
    pub date: String,
    pub name: String,
    pub state: i32,
}

#[post("/api/penalty/update")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match NaiveDate::parse_from_str(&request.date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => return Ok(HttpResponse::BadRequest().finish()),
    };

    if !(0..=4).contains(&request.state) {
        return Ok(HttpResponse::BadRequest().finish());
    }

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let updated = with_transaction_value_audited(move |transaction| {
        let Some(original) = Penalty::by_id(request.id, transaction)? else {
            return Ok((None, Vec::new()));
        };
        let mut penalty = original.clone();

        if let Some((_, initial_date)) = penalty.history.first_mut() {
            // Always update the initial date to the new date
            *initial_date = date;
        };
        if let Some((last_state, _)) = penalty.history.last() {
            // Only add a new history entry if the state has changed
            if *last_state != request.state {
                penalty
                    .history
                    .push((request.state, Utc::now().date_naive()));
            }
        };

        penalty.date = date;
        penalty.name = request.name;
        penalty.state = request.state;

        if penalty.update(transaction)? == 0 {
            return Ok((None, Vec::new()));
        }

        let record = AuditRecord::new(Category::Penalty, actor, "penalty.update")
            .target("penalty", penalty.id)
            .before(&original)
            .after(&penalty)
            .source("web:/api/penalty/update");

        Ok((Some(penalty), vec![record]))
    })
    .await?;

    Ok(match updated {
        Some(penalty) => HttpResponse::Ok().json(penalty),
        None => HttpResponse::NotFound().finish(),
    })
}
