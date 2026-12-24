mod access;
mod api_keys;
mod audit;
mod auth;
mod blueprints;
pub(crate) mod extensions;
mod health;
mod help;
mod instances;
mod panel_config;
mod panel_settings;
mod profile;
mod roles;
mod sessions;
mod themes;
mod users;
mod vnode_locations;
mod vnodes;
mod webhooks;
mod workspaces;

use crate::{
    browser_security, extractors::permissions::Require, permissions::Permission,
    response::ApiError, state::AppState,
};
use axum::{
    Router,
    extract::{DefaultBodyLimit, MatchedPath, Request},
    http::{HeaderValue, Method, header},
    middleware::{self, Next},
    response::Response,
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, Span};

const MAX_BODY_BYTES: usize = 16 * 1024;

pub fn routes(state: AppState) -> Router {
    let v1 = Router::new()
        .merge(admin_routes(state.clone()))
        .merge(access::routes())
        .merge(api_keys::routes())
        .merge(auth::routes())
        .merge(extensions::routes())
        .merge(health::routes())
        .merge(help::routes())
        .merge(instances::routes())
        .merge(panel_config::routes())
        .merge(profile::routes())
        .merge(roles::routes())
        .merge(sessions::routes())
        .merge(themes::routes())
        .merge(vnode_locations::routes())
        .merge(workspaces::routes());

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(browser_security::allow_origin))
        .allow_credentials(true)
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::IF_MATCH,
            axum::http::HeaderName::from_static("x-vpanel-client"),
        ])
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ]);

    Router::new()
        .nest("/v1", v1)
        .fallback(async || ApiError::NotFound)
        .method_not_allowed_fallback(async || ApiError::MethodNotAllowed)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(cors)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            browser_security::protect,
        ))
        .layer(middleware::from_fn(response_headers))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span)
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .with_state(state)
}

fn admin_routes(state: AppState) -> Router<AppState> {
    type AdminAccess = Require<{ Permission::AdminAccess as u16 }>;

    Router::new()
        .merge(api_keys::admin_routes())
        .merge(audit::admin_routes())
        .merge(blueprints::admin_routes())
        .merge(extensions::admin_routes())
        .merge(instances::admin_routes())
        .merge(panel_config::admin_routes())
        .merge(panel_settings::admin_routes())
        .merge(roles::admin_routes())
        .merge(themes::admin_routes(state.clone()))
        .merge(users::admin_routes())
        .merge(vnode_locations::admin_routes())
        .merge(vnodes::admin_routes())
        .merge(webhooks::admin_routes())
        .merge(workspaces::admin_routes())
        .route_layer(middleware::from_extractor_with_state::<AdminAccess, _>(
            state,
        ))
}

async fn response_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );

    response
}

fn request_span(request: &Request) -> Span {
    // Route templates avoid logging raw path identifiers or query strings.
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("<unknown>", MatchedPath::as_str);

    tracing::info_span!("request", method = %request.method(), path)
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

        let ids = crate::services::ids::IdService::unavailable();
        let passwords = crate::security::passwords::PasswordService::new()
            .await
            .unwrap();
        let mail = crate::integrations::mail::MailService::for_tests();
        let access = crate::services::access::AccessService::new(pool.clone());
        let roles =
            crate::services::roles::RoleService::new(pool.clone(), ids.clone(), access.clone());
        let encryption = crate::services::encryption::EncryptionService::for_tests();
        let services =
            crate::services::Services::new(pool, ids, passwords, mail, access, roles, encryption);
        let app = routes(crate::state::new(services, Vec::new()));

        for (method, uri, expected) in [
            ("GET", "/v1/health", StatusCode::OK),
            ("GET", "/v1/ready", StatusCode::SERVICE_UNAVAILABLE),
            ("POST", "/v1/health", StatusCode::METHOD_NOT_ALLOWED),
            ("GET", "/v1/missing", StatusCode::NOT_FOUND),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap();
            let response = app.clone().oneshot(request).await.unwrap();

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
