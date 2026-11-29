use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value};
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

    if !auth::verify(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match NaiveDate::parse_from_str(&request.date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => return Ok(HttpResponse::BadRequest().finish()),
    };

    if !(0..=4).contains(&request.state) {
        return Ok(HttpResponse::BadRequest().finish());
    }

    let updated = with_transaction_value(move |transaction| {
        let Some(mut penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok(None);
        };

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
            return Ok(None);
        }

        Ok(Some(penalty))
    })
    .await?;

    Ok(match updated {
        Some(penalty) => HttpResponse::Ok().json(penalty),
        None => HttpResponse::NotFound().finish(),
    })
}
