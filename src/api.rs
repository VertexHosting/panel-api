use crate::{handlers::health, response::ApiError, state::AppState};
use axum::extract::{MatchedPath, Request};
use axum::{Router, routing::get};
use tower_http::trace::{DefaultOnResponse, TraceLayer};
use tracing::Level;

pub fn routes(state: AppState) -> Router {
    let v1 = Router::new()
        .route("/health", get(health::live))
        .route("/ready", get(health::ready));

    Router::new()
        .nest("/v1", v1)
        .fallback(async || ApiError::NotFound)
        .method_not_allowed_fallback(async || ApiError::MethodNotAllowed)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(|request: &Request| {
                    let path = request
                        .extensions()
                        .get::<MatchedPath>()
                        .map_or("<unknown>", MatchedPath::as_str);
                    tracing::info_span!("request", method = %request.method(), path)
                })
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::StatusCode,
    };
    use sqlx::postgres::PgPoolOptions;
    use tower::ServiceExt;

    #[tokio::test]
    async fn routes_with_database_offline() {
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://localhost/panel_test")
            .unwrap();
        pool.close().await;
        let app = routes(AppState::new(pool));
        for (method, uri, expected) in [
            ("GET", "/v1/health", StatusCode::OK),
            ("GET", "/v1/ready", StatusCode::SERVICE_UNAVAILABLE),
            ("POST", "/v1/health", StatusCode::METHOD_NOT_ALLOWED),
            ("GET", "/v1/missing", StatusCode::NOT_FOUND),
        ] {
            let req = Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(req).await.unwrap();
            assert_eq!(response.status(), expected);
            let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
            let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(body["status"], expected.as_u16());
            assert!(body["code"].is_string());
            if expected.is_client_error() || expected.is_server_error() {
                assert!(body["data"]["message"].is_string());
            }
        }
    }
}
