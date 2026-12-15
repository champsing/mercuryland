use crate::audit::{Actor, AuditRecord, Category};
use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};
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

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let updated = with_transaction_value_audited(move |transaction| {
        let Some(mut penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok((false, Vec::new()));
        };
        let original = penalty.clone();

        penalty.detail = request.detail;

        if penalty.update_detail(transaction)? == 0 {
            return Ok((false, Vec::new()));
        }

        let record = AuditRecord::new(Category::Penalty, actor, "penalty.update_detail")
            .target("penalty", penalty.id)
            .before(&original)
            .after(&penalty)
            .source("web:/api/penalty/detail/update");

        Ok((true, vec![record]))
    })
    .await?;

    if updated {
        Ok(HttpResponse::Ok().json(serde_json::json!({ "success": true })))
    } else {
        Ok(HttpResponse::NotFound().finish())
    }
}
