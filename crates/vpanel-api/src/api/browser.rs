use crate::response::ApiError;
use axum::{
    extract::Request,
    http::{HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

#[derive(Clone, Copy)]
pub struct CookiePolicy {
    pub secure: bool,
}

pub async fn protect(mut request: Request, next: Next, origin: HeaderValue) -> Response {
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
        && (!browser || request.headers().get(header::ORIGIN) != Some(&origin))
    {
        return ApiError::Forbidden("Browser request origin was rejected").into_response();
    }
    // WebSocket handshakes use GET and cannot set the browser client header.
    if request.headers().contains_key(header::UPGRADE)
        && (cookie || request.headers().contains_key(header::ORIGIN))
        && request.headers().get(header::ORIGIN) != Some(&origin)
    {
        return ApiError::Forbidden("WebSocket origin was rejected").into_response();
    }
    let secure = !matches!(
        origin.to_str().ok(),
        Some("http://localhost:3000") | Some("http://127.0.0.1:3000")
    );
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
