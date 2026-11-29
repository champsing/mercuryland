use super::{claims_from_token, revoke};
use crate::{
    audit::{self, Actor, AuditRecord, Category},
    error::ServerError,
};
use actix_web::{HttpRequest, HttpResponse, Responder, post, web};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
struct Request {
    token: String,
}

#[post("/api/auth/logout")]
pub async fn handler(
    req: HttpRequest,
    request: web::Json<Request>,
) -> Result<impl Responder, ServerError> {
    let Some(claims) = claims_from_token(&request.token) else {
        return Ok(HttpResponse::Forbidden().finish());
    };

    revoke(&request.token, claims.exp);

    let peer_ip = req.peer_addr().map(|addr| addr.ip().to_string());
    audit::record(
        AuditRecord::new(
            Category::Auth,
            Actor::admin(claims.discord_id),
            "auth.logout",
        )
        .source("web:/api/auth/logout")
        .extra(json!({ "peer_ip": peer_ip })),
    );

    Ok(HttpResponse::Ok().finish())
}
