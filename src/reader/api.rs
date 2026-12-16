//! The API readers report to, see `docs/reader-protocol.md`.

use std::time::Instant;

use actix_web::{
    HttpRequest, HttpResponse, ResponseError,
    http::{
        StatusCode,
        header::{AUTHORIZATION, WWW_AUTHENTICATE},
    },
    web::{self, Bytes, Data, PayloadConfig, ServiceConfig},
};
use serde::{Deserialize, Serialize};

use super::{LiveReaders, Reader, Readers};
use crate::{cards::TagUid, playback::Playback};

/// A report is a few dozen bytes; anything much larger is a broken reader.
const MAX_BODY_BYTES: usize = 1024;

/// Errors of the reader API. Bodies are plain text for humans; readers only
/// look at the status.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("missing or invalid token")]
    Unauthorized,
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("database error")]
    Database(#[from] sqlx::Error),
}

impl ResponseError for ApiError {
    fn status_code(&self) -> StatusCode {
        match self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Database(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    fn error_response(&self) -> HttpResponse {
        let mut response = HttpResponse::build(self.status_code());
        match self {
            Self::Unauthorized => {
                response.insert_header((WWW_AUTHENTICATE, "Bearer"));
            }
            Self::BadRequest(_) => tracing::debug!(error = %self, "rejected reader request"),
            Self::Database(_) => tracing::error!(error = ?self, "reader request failed"),
        }
        response.body(self.to_string())
    }
}

/// Body of `PUT /api/v1/reader/state`. Unknown fields are ignored.
#[derive(Debug, Deserialize)]
struct StateReport {
    /// Required, but may be `null`: a reader that forgets the field must not
    /// be taken as reporting a removal. `deserialize_with` stops serde from
    /// defaulting a missing `Option` to `None`.
    #[serde(deserialize_with = "Option::deserialize")]
    tag: Option<TagUid>,
}

/// The reader whose token is in the `Authorization: Bearer` header.
async fn authenticate(request: &HttpRequest, readers: &Readers) -> Result<Reader, ApiError> {
    let token = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim())
        .ok_or(ApiError::Unauthorized)?;
    readers
        .authenticate(token)
        .await?
        .ok_or(ApiError::Unauthorized)
}

/// Body of `GET /api/v1/reader/me`. Deliberately small: anything added here
/// becomes protocol.
#[derive(Debug, Serialize)]
struct Me {
    id: String,
    label: String,
}

/// A reader checks its token and learns its label. Not a report: it doesn't
/// touch `LiveReaders`, so checking doesn't make a reader show as online.
async fn me(request: HttpRequest, readers: Data<Readers>) -> Result<HttpResponse, ApiError> {
    let reader = authenticate(&request, &readers).await?;
    Ok(HttpResponse::Ok().json(Me {
        id: reader.id.to_string(),
        label: reader.label,
    }))
}

/// A reader reports the tag on it. Content-Type isn't checked: the body is
/// always JSON, and small HTTP clients tend to forget the header.
async fn report_state(
    request: HttpRequest,
    body: Bytes,
    readers: Data<Readers>,
    live: Data<LiveReaders>,
    playback: Data<Playback>,
) -> Result<HttpResponse, ApiError> {
    let reader = authenticate(&request, &readers).await?;
    let report: StateReport =
        serde_json::from_slice(&body).map_err(|e| ApiError::BadRequest(e.to_string()))?;

    if let Some(event) = live.report(reader.id, report.tag, Instant::now()) {
        tracing::info!(reader = %reader.label, reader_id = %reader.id, "{event}");
        // In the background: Lyrion may take longer than the reader waits.
        playback.tag_event(reader, event);
    }
    Ok(HttpResponse::NoContent().finish())
}

pub fn init_routes(config: &mut ServiceConfig) {
    config.service(
        web::scope("/api/v1/reader")
            .app_data(PayloadConfig::new(MAX_BODY_BYTES))
            .route("/me", web::get().to(me))
            .route("/state", web::put().to(report_state)),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(body: &str) -> Result<Option<String>, serde_json::Error> {
        serde_json::from_str::<StateReport>(body).map(|r| r.tag.map(|t| t.to_string()))
    }

    #[test]
    fn parses_reports() {
        assert_eq!(
            parse(r#"{"tag": "04:e1"}"#).unwrap().as_deref(),
            Some("04E1")
        );
        assert_eq!(parse(r#"{"tag": null}"#).unwrap(), None);
        assert_eq!(
            parse(r#"{"tag": "04E1", "battery": 80}"#)
                .unwrap()
                .as_deref(),
            Some("04E1")
        );
    }

    #[test]
    fn rejects_invalid_reports() {
        for body in [
            "{}",
            r#"{"tag": ""}"#,
            r#"{"tag": "xyz"}"#,
            r#"{"tag": 4}"#,
            "null",
            "",
        ] {
            assert!(parse(body).is_err(), "{body:?}");
        }
    }
}
