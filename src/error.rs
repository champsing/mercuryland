use actix_web::{ResponseError, http::StatusCode};
use derive_more::{Display, From};
use google_youtube3::yup_oauth2;

#[derive(Debug, Display, From)]
pub enum ServerError {
    SystemTime(std::time::SystemTimeError),
    Io(std::io::Error),
    Jwt(jwt::Error),
    Json(serde_json::Error),
    Rusqlite(rusqlite::Error),
    SeaQuery(sea_query::error::Error),
    Serenity(serenity::Error),
    YupOauth2(yup_oauth2::Error),
    Google(google_youtube3::Error),
    Reqwest(reqwest::Error),
    Internal(String),
    /// A request collided with a uniqueness rule (for example `video.link`).
    #[from(ignore)]
    Conflict(String),
}

impl ResponseError for ServerError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::Conflict(_) => StatusCode::CONFLICT,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_maps_to_409() {
        let error = ServerError::Conflict("video_i0".into());
        assert_eq!(error.status_code(), StatusCode::CONFLICT);
    }

    #[test]
    fn other_variants_map_to_500() {
        let error = ServerError::Internal("boom".into());
        assert_eq!(error.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
