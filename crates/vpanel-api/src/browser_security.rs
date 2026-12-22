use crate::{response::ApiError, state::AppState};
use axum::{
    extract::{Request, State},
    http::{HeaderValue, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};

#[derive(Clone, Copy)]
pub struct CookiePolicy {
    pub secure: bool,
}

#[derive(Clone)]
struct TrustedOrigin;

pub(super) fn allow_origin(_: &HeaderValue, parts: &Parts) -> bool {
    parts.extensions.get::<TrustedOrigin>().is_some()
}

pub async fn protect(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    // CORS, browser writes and WebSocket upgrades must agree even during a URL change.
    let mut trusted = false;
    let mut secure = true;
    if let Some(origin) = request.headers().get(header::ORIGIN) {
        let Ok(expected) = state.services.panel_settings.get_frontend_origin().await else {
            return ApiError::Unavailable.into_response();
        };
        if origin == expected.as_str()
            && request.headers().get_all(header::ORIGIN).iter().count() == 1
        {
            request.extensions_mut().insert(TrustedOrigin);
            trusted = true;
            secure = !matches!(
                expected.as_str(),
                "http://localhost:3000" | "http://127.0.0.1:3000"
            );
        }
    }

    let browser = request.headers().contains_key("x-vpanel-client");
    let cookie = request
        .headers()
        .get(header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(';')
                .any(|p| p.trim().starts_with("vpanel_session="))
        });
    if (browser || cookie)
        && !matches!(
            *request.method(),
            Method::GET | Method::HEAD | Method::OPTIONS
        )
        && (!browser || !trusted)
    {
        return ApiError::Forbidden("Browser request origin was rejected").into_response();
    }
    // WebSocket handshakes use GET and cannot set the browser client header.
    if request.headers().contains_key(header::UPGRADE)
        && (cookie || request.headers().contains_key(header::ORIGIN))
        && !trusted
    {
        return ApiError::Forbidden("WebSocket origin was rejected").into_response();
    }
    request.extensions_mut().insert(CookiePolicy { secure });
    let clear = cookie
        && matches!(
            request.uri().path(),
            "/v1/auth/logout" | "/v1/me/password" | "/v1/me/sessions"
        )
        && request.method() != Method::GET
        || cookie && request.uri().path() == "/v1/me" && request.method() == Method::DELETE;
    let mut response = next.run(request).await;
    if clear
        && response.status().is_success()
        && let Ok(value) = HeaderValue::from_str(&cookie_header("", 0, secure))
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

pub fn cookie_header(token: &str, seconds: i64, secure: bool) -> String {
    format!(
        "vpanel_session={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{}",
        if secure { "; Secure" } else { "" }
    )
}
