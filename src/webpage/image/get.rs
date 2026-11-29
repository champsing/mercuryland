use crate::{database::image::Image, error::ServerError, webpage::with_transaction_value};
use actix_web::{HttpResponse, Responder, get, web};
use uuid::Uuid;

#[get("/api/image/get/{name}")]
pub async fn handler(path: web::Path<String>) -> Result<impl Responder, ServerError> {
    let name_str = path.into_inner();
    let name = match Uuid::parse_str(&name_str) {
        Ok(uuid) => uuid,
        Err(_) => return Ok(HttpResponse::BadRequest().body("Invalid UUID")),
    };

    let image =
        with_transaction_value(move |transaction| Image::by_name(&name, transaction)).await?;

    Ok(match image {
        Some(image) => HttpResponse::Ok()
            .insert_header(("Cache-Control", "public, max-age=31536000, immutable"))
            .insert_header(("ETag", format!(r#""{}""#, name)))
            .content_type(image.mime)
            .body(image.data),
        None => HttpResponse::NotFound().finish(),
    })
}
