use teloxide::types::Update;
use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::request::{Bytes, FromRequest, headers, method, uri};
use topcoat::router::response::{IntoResponse, Response};
use topcoat::router::{Body, HeaderMap, Method, RouteFn, RouteFuture, StatusCode};

use crate::bot::commands;
use crate::state::{self, AppState};
use crate::store;

/// Builds the webhook route at runtime because the configured webhook path is
/// only known after configuration is loaded. The catch-all accepts every
/// method so unmatched requests still return 404 rather than 405; requests
/// outside the configured webhook path are rejected as not found.
pub(crate) fn route() -> RouteFn {
    RouteFn::new(topcoat::router::Methods::Any, "/{*path}", handle_route)
}

fn handle_route<'a>(cx: &'a Cx, body: Body) -> RouteFuture<'a> {
    Box::pin(handle(cx, body))
}

async fn handle(cx: &Cx, body: Body) -> Result<Response> {
    if *method(cx) != Method::POST {
        return StatusCode::NOT_FOUND.into_response(cx);
    }

    let state = state::state(cx).clone();
    let path = uri(cx).path().to_string();
    let prefix = format!("{}/", state.config.webhook_path.trim_end_matches('/'));
    let expected = format!("{prefix}{}", state.config.webhook_secret);
    if path != expected {
        if path.starts_with(&prefix) {
            tracing::warn!("rejected telegram webhook with a bad secret");
            return StatusCode::UNAUTHORIZED.into_response(cx);
        }
        return StatusCode::NOT_FOUND.into_response(cx);
    }
    if !verify_header(&state, headers(cx)) {
        tracing::warn!("rejected telegram webhook with a bad header");
        return StatusCode::UNAUTHORIZED.into_response(cx);
    }

    let bytes = Bytes::from_request(cx, body).await?;
    let update: Update = match serde_json::from_slice(&bytes) {
        Ok(update) => update,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(cx),
    };

    let update_id = update.id.0 as i64;
    match store::run(&state.pool, move |db| store::register_update(db, update_id)).await {
        Ok(true) => {}
        // Duplicate delivery: already handled.
        Ok(false) => return StatusCode::OK.into_response(cx),
        Err(e) => {
            tracing::error!("failed to register update: {e}");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response(cx);
        }
    }

    match commands::handle_update(&state, update).await {
        Ok(()) => StatusCode::OK.into_response(cx),
        Err(e) => {
            tracing::error!("failed to handle update: {e}");
            // Release the claim so Telegram's retry reprocesses the update.
            let _ = store::run(&state.pool, move |conn| {
                store::forget_update(conn, update_id)?;
                Ok(())
            })
            .await;
            StatusCode::INTERNAL_SERVER_ERROR.into_response(cx)
        }
    }
}

fn verify_header(state: &AppState, headers: &HeaderMap) -> bool {
    headers
        .get("x-telegram-bot-api-secret-token")
        .and_then(|value| value.to_str().ok())
        .map(|value| constant_time_eq(value.as_bytes(), state.config.webhook_secret.as_bytes()))
        .unwrap_or(false)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constant_time_equality() {
        assert!(constant_time_eq(b"secret", b"secret"));
        assert!(!constant_time_eq(b"secret", b"secrez"));
        assert!(!constant_time_eq(b"secret", b"secret-longer"));
        assert!(constant_time_eq(b"", b""));
    }
}
