use crate::{database, error::ServerError, webpage::auth, webpage::run_blocking};
use actix_web::{HttpRequest, HttpResponse, Responder, get};
use chrono::Utc;

#[get("/api/setting/backup")]
pub async fn handler(req: HttpRequest) -> Result<impl Responder, ServerError> {
    if auth::extract_admin_claims(&req).is_none() {
        return Ok(HttpResponse::Forbidden().finish());
    }

    let data = run_blocking(database::backup_database).await?;

    let now = Utc::now();
    let filename = format!("sqlite-{}.db", now.format("%Y-%m-%dT%H-%M-%S%.3fZ"));

    Ok(HttpResponse::Ok()
        .content_type("application/octet-stream")
        .append_header((
            "Content-Disposition",
            format!("attachment; filename=\"{}\"", filename),
        ))
        .body(data))
}
