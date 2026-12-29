use std::io::Read;

use flate2::read::GzDecoder;
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::error::{bad_request, content_too_large};
use topcoat::router::request::{Request, headers, parts};
use topcoat::router::response::Response;
use topcoat::router::tower::TowerLayer;
use topcoat::router::{
    Body, BodyLimit, Layer, LayerFuture, Next, Path, Router, StatusCode, body_limit, header, route,
    to_bytes,
};
use tower::ServiceBuilder;
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::trace::{DefaultOnFailure, DefaultOnResponse, TraceLayer};
use tracing::Level;

use crate::bot::webhook;
use crate::state::AppState;
use crate::{api, web};

pub fn app(state: AppState) -> Router {
    // Leave room for JSON/urlencoded escaping overhead on top of the content.
    let body_limit = state
        .config
        .max_content_bytes
        .saturating_mul(4)
        .saturating_add(64 * 1024);

    let middleware = ServiceBuilder::new()
        .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request<Body>| {
                    let request_id = request
                        .headers()
                        .get("x-request-id")
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or("-");
                    tracing::info_span!(
                        "http",
                        method = %request.method(),
                        uri = %request.uri(),
                        request_id = %request_id,
                    )
                })
                .on_response(DefaultOnResponse::new().level(Level::INFO))
                // Topcoat redirects and 404s travel through the tower stack as
                // errors before the router turns them into responses.
                .on_failure(DefaultOnFailure::new().level(Level::DEBUG)),
        )
        .layer(PropagateRequestIdLayer::x_request_id());

    Router::builder()
        .layout(web::root_layout)
        .page(web::list)
        .page(web::new_form)
        .page(web::create)
        .page(web::created)
        .route(web::read)
        .route(api::create)
        .route(api::list)
        .route(webhook::route())
        .route(healthz)
        .with(state)
        .with(BodyLimit::max(body_limit))
        .layer(DecompressLayer)
        .layer(TowerLayer::new(middleware))
        .build()
}

struct DecompressLayer;

impl Layer for DecompressLayer {
    fn path(&self) -> Option<&Path> {
        None
    }

    fn handle<'a>(&'a self, cx: &'a Cx, body: Body, next: Next<'a>) -> LayerFuture<'a> {
        Box::pin(decompress(cx, body, next))
    }
}

/// Decompresses gzip request bodies before handlers run.
async fn decompress(cx: &Cx, body: Body, next: Next<'_>) -> Result<Response> {
    let encoding = headers(cx)
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase());

    let Some(encoding) = encoding else {
        return next.run(cx, body).await;
    };
    if encoding != "gzip" {
        let mut response = Response::new(Body::from("unsupported content encoding"));
        *response.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return Ok(response);
    }

    let limit = body_limit(cx);
    let compressed = to_bytes(body, limit).await?;
    let decompressed = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let decoder = GzDecoder::new(&compressed[..]);
        let mut output = Vec::new();
        decoder
            .take(limit.saturating_add(1) as u64)
            .read_to_end(&mut output)?;
        Ok(output)
    })
    .await
    .map_err(|error| topcoat::Error::msg(format!("gzip decompression task failed: {error}")))?
    .map_err(|error| bad_request(format!("invalid gzip request body: {error}")))?;

    if decompressed.len() > limit {
        return Err(content_too_large().into());
    }

    let mut request_parts = parts(cx).clone();
    request_parts.headers.remove(header::CONTENT_ENCODING);
    request_parts.headers.remove(header::CONTENT_LENGTH);
    let cx = cx.with(request_parts);
    next.run(&cx, Body::from(decompressed)).await
}

#[route(GET "/healthz")]
pub(crate) async fn healthz(cx: &Cx) -> Result<&'static str> {
    let _ = cx;
    Ok("ok")
}
