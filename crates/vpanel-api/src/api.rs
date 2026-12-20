mod access;
pub(crate) mod browser;
pub mod extensions;
mod instances;
mod inventory;
mod workspaces;

use crate::{
    extractors::permissions::Require,
    handlers::{
        api_keys, auth, health, help, panel_config, profile, sessions, themes, vnode_locations,
        workspaces::lookup,
    },
    permissions::Permission,
    response::ApiError,
    services::api_keys::Scope as KeyScope,
    state::AppState,
};
use axum::{
    Router,
    extract::{DefaultBodyLimit, MatchedPath, Request},
    http::{HeaderValue, Method, header},
    middleware::{self, Next},
    response::Response,
    routing::{get, post, put},
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, Span};

const MAX_BODY_BYTES: usize = 16 * 1024;

fn admin_routes(state: AppState) -> Router<AppState> {
    type AdminAccess = Require<{ Permission::AdminAccess as u16 }>;

    let library = Router::new()
        .route("/themes", get(themes::list).post(themes::import))
        .route(
            "/themes/{id}",
            put(themes::editor::replace).delete(themes::delete),
        )
        .route("/themes/editor/open", post(themes::editor::open))
        .route("/themes/editor/build", post(themes::editor::build))
        .route("/themes/editor/preview", post(themes::editor::preview))
        .route("/themes/{id}/editor", get(themes::editor::stored))
        .route("/themes/{id}/download", get(themes::download))
        .route("/themes/{id}/thumbnail", get(themes::thumbnail))
        .route("/themes/{id}/preview", get(themes::preview))
        .route(
            "/themes/{id}/preview/assets/{*path}",
            get(themes::preview_asset),
        )
        .route_layer(middleware::from_extractor_with_state::<
            Require<{ Permission::PanelConfigView as u16 }>,
            _,
        >(state.clone()));

    Router::new()
        .merge(library)
        .route(
            "/panel-config/settings",
            get(panel_config::settings).patch(panel_config::update_settings),
        )
        .route(
            "/panel-config/settings/smtp/check",
            post(panel_config::check_smtp),
        )
        .route(
            "/panel-config/presets",
            get(panel_config::list).post(panel_config::create),
        )
        .route(
            "/panel-config/presets/{id}",
            put(panel_config::update).delete(panel_config::delete),
        )
        .route(
            "/panel-config/presets/{id}/activate",
            post(panel_config::activate),
        )
        .route(
            "/api-keys",
            get(api_keys::list)
                .post(api_keys::create)
                .layer(axum::Extension(KeyScope::Panel)),
        )
        .route(
            "/api-keys/{id}",
            axum::routing::delete(api_keys::revoke).layer(axum::Extension(KeyScope::Panel)),
        )
        .merge(extensions::admin_routes())
        .merge(access::admin_routes())
        .merge(inventory::routes())
        .merge(instances::admin_routes())
        .route("/workspaces/lookup", get(lookup))
        .route_layer(middleware::from_extractor_with_state::<AdminAccess, _>(
            state,
        ))
}

pub fn routes(state: AppState) -> Router {
    let v1 = Router::new()
        .merge(admin_routes(state.clone()))
        .merge(extensions::routes())
        .merge(access::routes())
        .merge(instances::routes())
        .merge(workspaces::routes())
        .route("/themes/{id}/theme.css", get(themes::stylesheet))
        .route("/themes/{id}/assets/{*path}", get(themes::asset))
        .route("/panel-config", get(panel_config::current))
        .route("/public/locations", get(vnode_locations::directory))
        .route("/help", get(help::guides))
        .route("/health", get(health::live))
        .route("/ready", get(health::ready))
        .route("/auth/setup", post(auth::setup))
        .route("/auth/register", post(auth::register))
        .route("/auth/login", post(auth::login))
        .route("/auth/logout", post(sessions::logout))
        .route("/auth/verify-email", post(auth::verify_email))
        .route("/auth/verify-email-change", post(auth::verify_email_change))
        .route("/auth/resend-verification", post(auth::resend_verification))
        .route("/auth/forgot-password", post(auth::forgot_password))
        .route("/auth/reset-password", post(auth::reset_password))
        .route(
            "/me",
            get(profile::get)
                .patch(profile::update)
                .delete(profile::delete),
        )
        .route(
            "/me/api-keys",
            get(api_keys::list)
                .post(api_keys::create)
                .layer(axum::Extension(KeyScope::Personal)),
        )
        .route(
            "/me/api-keys/{id}",
            axum::routing::delete(api_keys::revoke).layer(axum::Extension(KeyScope::Personal)),
        )
        .route("/me/password", put(profile::change_password))
        .route("/me/email", post(profile::change_email))
        .route(
            "/me/sessions",
            get(sessions::list).delete(sessions::revoke_all),
        )
        .route("/me/sessions/{id}", axum::routing::delete(sessions::revoke));

    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(browser::allow_origin))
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
            browser::protect,
        ))
        .layer(middleware::from_fn(response_headers))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span)
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
        .with_state(state)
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
        let app = routes(crate::state::new(services));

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
