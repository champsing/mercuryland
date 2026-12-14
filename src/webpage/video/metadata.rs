use crate::error::ServerError;
use actix_web::{HttpResponse, Responder, post, web};
use regex::Regex;
use reqwest;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct MetadataRequest {
    pub url: String,
}

#[derive(Serialize)]
pub struct MetadataResponse {
    pub title: Option<String>,
    pub date: Option<String>,
    #[serde(rename = "durationSeconds")]
    pub duration_seconds: Option<u64>,
}

/// Parses YouTube's ISO-8601 microdata duration (`PT1H2M3S`) into seconds.
///
/// Returns `None` when the value does not start with `PT` or carries no
/// recognised duration component.
fn parse_iso8601_duration(value: &str) -> Option<u64> {
    let content = value.strip_prefix("PT")?;

    let mut total_seconds = 0u64;
    let mut current_num = String::new();
    let mut found_component = false;

    for c in content.chars() {
        if c.is_ascii_digit() {
            current_num.push(c);
            continue;
        }

        if current_num.is_empty() {
            continue;
        }

        let num: u64 = current_num.parse().ok()?;
        match c {
            'H' => {
                total_seconds += num * 3600;
                found_component = true;
            }
            'M' => {
                total_seconds += num * 60;
                found_component = true;
            }
            'S' => {
                total_seconds += num;
                found_component = true;
            }
            _ => {}
        }
        current_num.clear();
    }

    found_component.then_some(total_seconds)
}

#[post("/api/video/metadata")]
pub async fn handler(req: web::Json<MetadataRequest>) -> Result<impl Responder, ServerError> {
    let url = format!("https://www.youtube.com/watch?v={}", &req.url);

    // Simple HTTP request since microdata is available without complex headers
    let client = reqwest::Client::new();
    let html = client.get(&url).send().await?.text().await?;

    // Extract title from itemprop="name"
    let title_re = Regex::new(r#"<meta\s+itemprop="name"\s+content="([^"]+)""#).unwrap();
    let title = title_re
        .captures(&html)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string());

    // Extract upload date from itemprop="uploadDate"
    let date_re = Regex::new(r#"<meta\s+itemprop="uploadDate"\s+content="([^"]+)""#).unwrap();
    let date = date_re
        .captures(&html)
        .and_then(|caps| caps.get(1))
        .map(|m| m.as_str().to_string());

    // Extract duration from itemprop="duration" as seconds
    let duration_re = Regex::new(r#"<meta\s+itemprop="duration"\s+content="([^"]+)""#).unwrap();
    let duration_seconds = duration_re
        .captures(&html)
        .and_then(|caps| caps.get(1))
        .and_then(|m| parse_iso8601_duration(m.as_str()));

    // If we found metadata, return it
    if title.is_some() || date.is_some() || duration_seconds.is_some() {
        return Ok(HttpResponse::Ok().json(MetadataResponse {
            title,
            date,
            duration_seconds,
        }));
    }

    // Fallback: try to extract title from page title tag
    let title_re = Regex::new(r#"<title[^>]*>(.*?)</title>"#).unwrap();
    if let Some(caps) = title_re.captures(&html) {
        let title = caps.get(1).unwrap().as_str().trim();
        // Remove " - YouTube" suffix if present
        let clean_title = title.strip_suffix(" - YouTube").unwrap_or(title);

        return Ok(HttpResponse::Ok().json(MetadataResponse {
            title: Some(clean_title.to_string()),
            date: None,
            duration_seconds: None,
        }));
    }

    Ok(HttpResponse::BadRequest().body("Failed to extract metadata"))
}

#[cfg(test)]
mod tests {
    use super::parse_iso8601_duration;

    #[test]
    fn parses_hours_minutes_and_seconds() {
        assert_eq!(parse_iso8601_duration("PT45S"), Some(45));
        assert_eq!(parse_iso8601_duration("PT3M12S"), Some(192));
        assert_eq!(parse_iso8601_duration("PT1H2M3S"), Some(3723));
        assert_eq!(parse_iso8601_duration("PT1H"), Some(3600));
    }

    #[test]
    fn rejects_values_without_a_pt_prefix_or_digits() {
        assert_eq!(parse_iso8601_duration("3M12S"), None);
        assert_eq!(parse_iso8601_duration("PT"), None);
        assert_eq!(parse_iso8601_duration("nonsense"), None);
        assert_eq!(parse_iso8601_duration(""), None);
    }
}
