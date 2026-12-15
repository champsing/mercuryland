use crate::audit::{Actor, AuditRecord, Category};
use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};
use actix_web::{HttpResponse, Responder, post, web};
use chrono::NaiveDate;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub date: String,
    pub name: String,
    pub detail: String,
    pub state: i32,
}

#[post("/api/penalty/insert")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let date = match NaiveDate::parse_from_str(&request.date, "%Y-%m-%d") {
        Ok(date) => date,
        Err(_) => return Ok(HttpResponse::BadRequest().finish()),
    };

    let history = if request.state == 0 {
        vec![(0, date)]
    } else if request.state == 1 {
        vec![(0, date), (1, date)]
    } else {
        return Ok(HttpResponse::BadRequest().finish());
    };

    let mut penalty = Penalty {
        id: 0,
        date,
        name: request.name,
        detail: request.detail,
        state: request.state,
        history,
    };

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let penalty = with_transaction_value_audited(move |transaction| {
        penalty.insert(transaction)?;

        let record = AuditRecord::new(Category::Penalty, actor, "penalty.insert")
            .target("penalty", penalty.id)
            .after(&penalty)
            .source("web:/api/penalty/insert");

        Ok((penalty, vec![record]))
    })
    .await?;

    Ok(HttpResponse::Ok().json(penalty))
}
