//! actix-web middleware that reloads open browser pages when the server
//! restarts — handy with `cargo watch` / `watchexec` during development.
//!
//! It adds a small script tag to every HTML page. The script polls the
//! server for an id that is unique to the running process (the *boot id*).
//! While the server is down it shows an overlay; as soon as it answers with a
//! new boot id, the page reloads.
//!
//! It works with any template engine and needs no extra route: the middleware
//! answers its own endpoints below [`LiveReload::prefix`] (default
//! `/_livereload`).
//!
//! ```no_run
//! use actix_web::{App, HttpServer, middleware::Condition};
//! use actix_web_livereload::LiveReload;
//!
//! # async fn run() -> std::io::Result<()> {
//! // Create it once, outside the factory closure: every worker must share
//! // the same boot id, or pages would reload endlessly.
//! let livereload = LiveReload::new();
//! let enabled = cfg!(debug_assertions);
//!
//! HttpServer::new(move || {
//!     App::new().wrap(Condition::new(enabled, livereload.clone()))
//! })
//! .bind(("127.0.0.1", 8080))?
//! .run()
//! .await
//! # }
//! ```
//!
//! # What gets modified
//!
//! The script is inserted before the last `</body>` of responses that
//!
//! - have a `text/html` content type,
//! - have a body of known size (streamed bodies pass through untouched),
//! - are not already encoded (`Content-Encoding`): register this middleware
//!   *before* `Compress`, so it runs on the uncompressed body.
//!
//! Fragments without `</body>` (e.g. htmx partials) are left alone. When a
//! full page is swapped into an existing document (htmx `hx-boost`, Turbo),
//! the script notices it is already running and does nothing.
//!
//! # Customising the UI
//!
//! The client dispatches `livereload:disconnected`, `livereload:connected`
//! and `livereload:reload` events on `document`. To draw your own UI, turn
//! the built-in overlay off with [`LiveReload::overlay`] and listen for them.

use std::{
    future::{Future, Ready, ready},
    pin::Pin,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use actix_web::{
    Error, HttpResponse,
    body::{BodySize, BoxBody, MessageBody, to_bytes},
    dev::{Service, ServiceRequest, ServiceResponse, Transform, forward_ready},
    error::ErrorInternalServerError,
    http::{
        Method,
        header::{self, CacheControl, CacheDirective},
    },
    web::Bytes,
};

const CLIENT_JS: &str = include_str!("client.js");

/// The live reload middleware. Cheap to clone; clones share one boot id.
#[derive(Clone)]
pub struct LiveReload {
    boot_id: Arc<str>,
    prefix: Arc<str>,
    poll_interval: Duration,
    overlay: bool,
}

impl LiveReload {
    /// A new instance with a fresh boot id.
    ///
    /// Call this once per server process, outside `HttpServer::new`.
    #[allow(clippy::new_without_default)] // every call yields a new boot id
    pub fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let pid = std::process::id();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        Self {
            boot_id: format!("{nanos:x}-{pid:x}-{n:x}").into(),
            prefix: "/_livereload".into(),
            poll_interval: Duration::from_secs(1),
            overlay: true,
        }
    }

    /// Path prefix for the middleware's own endpoints. Default: `/_livereload`.
    ///
    /// # Panics
    ///
    /// If `prefix` does not start with `/`, ends with `/`, or contains
    /// characters that are not safe in an HTML attribute.
    pub fn prefix(mut self, prefix: &str) -> Self {
        assert!(
            prefix.len() > 1
                && prefix.starts_with('/')
                && !prefix.ends_with('/')
                && !prefix.contains(['"', '\'', '<', '>', '&']),
            "invalid live reload prefix: {prefix:?}"
        );
        self.prefix = prefix.into();
        self
    }

    /// How often the browser checks the server. Default: one second.
    pub fn poll_interval(mut self, interval: Duration) -> Self {
        self.poll_interval = interval;
        self
    }

    /// Show the built-in "server unavailable" overlay. Default: `true`.
    pub fn overlay(mut self, show: bool) -> Self {
        self.overlay = show;
        self
    }

    /// The id that identifies this server process.
    pub fn boot_id(&self) -> &str {
        &self.boot_id
    }

    fn client_path(&self) -> String {
        format!("{}/client.js", self.prefix)
    }

    fn boot_id_path(&self) -> String {
        format!("{}/boot-id", self.prefix)
    }

    fn script_tag(&self) -> String {
        format!(
            r#"<script src="{src}" data-boot-id="{boot_id}" data-endpoint="{endpoint}" data-interval="{interval}" data-overlay="{overlay}"></script>"#,
            src = self.client_path(),
            boot_id = self.boot_id,
            endpoint = self.boot_id_path(),
            interval = self.poll_interval.as_millis(),
            overlay = self.overlay,
        )
    }
}

impl<S, B> Transform<S, ServiceRequest> for LiveReload
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<BoxBody>;
    type Error = Error;
    type Transform = LiveReloadMiddleware<S>;
    type InitError = ();
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(LiveReloadMiddleware {
            service: Rc::new(service),
            inner: Rc::new(Inner {
                client_path: self.client_path(),
                boot_id_path: self.boot_id_path(),
                script_tag: Bytes::from(self.script_tag()),
                config: self.clone(),
            }),
        }))
    }
}

struct Inner {
    config: LiveReload,
    client_path: String,
    boot_id_path: String,
    script_tag: Bytes,
}

/// The service produced by [`LiveReload`].
pub struct LiveReloadMiddleware<S> {
    service: Rc<S>,
    inner: Rc<Inner>,
}

type LocalBoxFuture<T> = Pin<Box<dyn Future<Output = T>>>;

impl<S, B> Service<ServiceRequest> for LiveReloadMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    B: MessageBody + 'static,
{
    type Response = ServiceResponse<BoxBody>;
    type Error = Error;
    type Future = LocalBoxFuture<Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        if matches!(*req.method(), Method::GET | Method::HEAD) {
            let path = req.path();
            if path == self.inner.client_path {
                let res = HttpResponse::Ok()
                    .content_type("text/javascript; charset=utf-8")
                    .insert_header(CacheControl(vec![CacheDirective::NoCache]))
                    .body(CLIENT_JS);
                return Box::pin(ready(Ok(req.into_response(res))));
            }
            if path == self.inner.boot_id_path {
                let res = HttpResponse::Ok()
                    .content_type("text/plain; charset=utf-8")
                    .insert_header(CacheControl(vec![CacheDirective::NoStore]))
                    .body(self.inner.config.boot_id.to_string());
                return Box::pin(ready(Ok(req.into_response(res))));
            }
        }

        let service = Rc::clone(&self.service);
        let inner = Rc::clone(&self.inner);
        Box::pin(async move {
            let res = service.call(req).await?;
            inject(res, &inner.script_tag).await
        })
    }
}

async fn inject<B>(res: ServiceResponse<B>, tag: &Bytes) -> Result<ServiceResponse<BoxBody>, Error>
where
    B: MessageBody + 'static,
{
    let headers = res.headers();
    let is_html = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim_start().starts_with("text/html"));
    let is_encoded = headers.contains_key(header::CONTENT_ENCODING);
    let is_sized = matches!(res.response().body().size(), BodySize::Sized(n) if n > 0);

    if !is_html || is_encoded || !is_sized {
        return Ok(res.map_into_boxed_body());
    }

    let (req, res) = res.into_parts();
    let (mut res, body) = res.into_parts();
    let body = to_bytes(body)
        .await
        .map_err(|e| ErrorInternalServerError(e.into()))?;

    let body = match find_body_end(&body) {
        Some(pos) => {
            let mut out = Vec::with_capacity(body.len() + tag.len());
            out.extend_from_slice(&body[..pos]);
            out.extend_from_slice(tag);
            out.extend_from_slice(&body[pos..]);
            res.headers_mut().remove(header::CONTENT_LENGTH);
            res.headers_mut().remove(header::ETAG);
            Bytes::from(out)
        }
        None => body,
    };

    Ok(ServiceResponse::new(req, res.set_body(BoxBody::new(body))))
}

/// Byte offset of the last `</body>` (ASCII case-insensitive).
fn find_body_end(html: &[u8]) -> Option<usize> {
    const NEEDLE: &[u8] = b"</body>";
    html.windows(NEEDLE.len())
        .rposition(|w| w.eq_ignore_ascii_case(NEEDLE))
}

#[cfg(test)]
mod tests {
    use actix_web::{App, HttpResponse, http::StatusCode, test as atest, web};

    use super::*;

    const PAGE: &str = "<html><body><p>hi</p></body></html>";

    fn html(body: &'static str) -> HttpResponse {
        HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(body)
    }

    async fn get(lr: LiveReload, uri: &str) -> (StatusCode, String) {
        let app = atest::init_service(
            App::new()
                .wrap(lr)
                .route("/", web::get().to(|| async { html(PAGE) }))
                .route("/partial", web::get().to(|| async { html("<p>x</p>") }))
                .route(
                    "/json",
                    web::get().to(|| async { HttpResponse::Ok().json(PAGE) }),
                )
                .route(
                    "/gzip",
                    web::get().to(|| async {
                        HttpResponse::Ok()
                            .content_type("text/html")
                            .insert_header((header::CONTENT_ENCODING, "gzip"))
                            .body(PAGE)
                    }),
                ),
        )
        .await;
        let res = atest::call_service(&app, atest::TestRequest::get().uri(uri).to_request()).await;
        let status = res.status();
        let body = atest::read_body(res).await;
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[actix_web::test]
    async fn injects_script_before_closing_body() {
        let lr = LiveReload::new();
        let (_, body) = get(lr.clone(), "/").await;
        let expected = format!("<p>hi</p>{}</body></html>", lr.script_tag());
        assert!(body.ends_with(&expected), "{body}");
        assert!(body.contains(r#"src="/_livereload/client.js""#));
    }

    #[actix_web::test]
    async fn leaves_other_responses_alone() {
        for uri in ["/partial", "/json", "/gzip"] {
            let (_, body) = get(LiveReload::new(), uri).await;
            assert!(!body.contains("_livereload"), "{uri}: {body}");
        }
    }

    #[actix_web::test]
    async fn serves_boot_id_and_client() {
        let lr = LiveReload::new();
        let (status, body) = get(lr.clone(), "/_livereload/boot-id").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, lr.boot_id());

        let (status, body) = get(lr, "/_livereload/client.js").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body, CLIENT_JS);
    }

    #[actix_web::test]
    async fn honours_custom_prefix() {
        let lr = LiveReload::new().prefix("/dev/reload");
        let (status, _) = get(lr.clone(), "/dev/reload/boot-id").await;
        assert_eq!(status, StatusCode::OK);
        let (_, body) = get(lr, "/").await;
        assert!(body.contains(r#"src="/dev/reload/client.js""#));
    }

    #[test]
    fn clones_share_boot_id_new_instances_do_not() {
        let lr = LiveReload::new();
        assert_eq!(lr.clone().boot_id(), lr.boot_id());
        assert_ne!(LiveReload::new().boot_id(), lr.boot_id());
    }

    #[test]
    #[should_panic(expected = "invalid live reload prefix")]
    fn rejects_bad_prefix() {
        let _ = LiveReload::new().prefix("/x\"");
    }

    #[test]
    fn finds_last_closing_body_tag() {
        assert_eq!(find_body_end(b"<body>x</BODY>"), Some(7));
        assert_eq!(find_body_end(b"<p>partial</p>"), None);
    }
}
