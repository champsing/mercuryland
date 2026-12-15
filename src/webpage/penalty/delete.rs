use crate::audit::{Actor, AuditRecord, Category};
use crate::database::penalty::Penalty;
use crate::error::ServerError;
use crate::webpage::{auth, with_transaction_value_audited};
use actix_web::{HttpResponse, Responder, post, web};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
pub struct Request {
    pub token: String,
    pub id: i64,
}

#[post("/api/penalty/delete")]
pub async fn handler(request: web::Json<Request>) -> Result<impl Responder, ServerError> {
    let request = request.into_inner();

    if !auth::verify_admin(&request.token) {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let actor = auth::claims_from_token(&request.token)
        .map(|claims| Actor::admin(claims.discord_id))
        .unwrap_or_else(Actor::anonymous);

    let deleted = with_transaction_value_audited(move |transaction| {
        let Some(penalty) = Penalty::by_id(request.id, transaction)? else {
            return Ok((false, Vec::new()));
        };

        let report = penalty.delete_with_report(transaction)?;
        if report.deleted == 0 {
            return Ok((false, Vec::new()));
        }

        let record = AuditRecord::new(Category::Penalty, actor, "penalty.delete")
            .target("penalty", penalty.id)
            .before(&penalty)
            .extra(json!({ "reindexed": report.reindexed }))
            .source("web:/api/penalty/delete");

        Ok((true, vec![record]))
    })
    .await?;

    if deleted {
        Ok(HttpResponse::Ok().finish())
    } else {
        Ok(HttpResponse::NotFound().finish())
    }
}
