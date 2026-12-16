//! `GET /api/info`: tells readers that this is ferrisound and which reader-API
//! versions it speaks. See "Checking the settings" in `docs/reader-protocol.md`.
//!
//! Public and unversioned on purpose: readers use it to find the API version,
//! so its path must not change when a new version arrives.

use actix_web::{HttpResponse, http::header::CacheControl, http::header::CacheDirective};
use serde::Serialize;

/// Reader-API major versions this server supports.
const API_VERSIONS: &[u32] = &[1];

#[derive(Debug, Serialize)]
struct ApiInfo {
    /// Always `"ferrisound"`; the field readers match on.
    service: &'static str,
    /// For display only; readers must not parse it.
    version: &'static str,
    api: &'static [u32],
}

/// Doesn't touch the database: it only says "this is ferrisound", so it must
/// answer even while SQLite is slow.
pub async fn api_info() -> HttpResponse {
    HttpResponse::Ok()
        .insert_header(CacheControl(vec![CacheDirective::NoCache]))
        .json(ApiInfo {
            service: "ferrisound",
            version: env!("CARGO_PKG_VERSION"),
            api: API_VERSIONS,
        })
}
