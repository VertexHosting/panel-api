use crate::{response::ApiError, services::sessions::Login, state::AppState};
use axum::{
    extract::{FromRequestParts, MatchedPath},
    http::{Method, header, request::Parts},
};

pub struct Authenticated(pub Login);

impl FromRequestParts<AppState> for Authenticated {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(principal) = parts.extensions.get::<Login>() {
            return Ok(Self(principal.clone()));
        }

        if parts.headers.get_all(header::AUTHORIZATION).iter().count() > 1 {
            return Err(ApiError::Unauthorized);
        }
        let bearer = parts.headers.contains_key(header::AUTHORIZATION);
        let token = if let Some(authorization) = parts.headers.get(header::AUTHORIZATION) {
            let authorization = authorization.to_str().map_err(|_| ApiError::Unauthorized)?;
            let (scheme, token) = authorization
                .split_once(' ')
                .ok_or(ApiError::Unauthorized)?;
            if !scheme.eq_ignore_ascii_case("bearer") || token.contains(char::is_whitespace) {
                return Err(ApiError::Unauthorized);
            }
            token
        } else {
            parts
                .headers
                .get(header::COOKIE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| {
                    v.split(';')
                        .find_map(|p| p.trim().strip_prefix("vpanel_session="))
                })
                .ok_or(ApiError::Unauthorized)?
        };

        let login = state.services.sessions.authenticate(token, bearer).await?;
        let allowed = match &login {
            Login::User(user) if user.scope.key_permissions.is_none() => true,
            Login::User(_) => key_route(parts, false),
            Login::PanelKey(_) => key_route(parts, true),
        };
        if !allowed {
            return Err(ApiError::Forbidden("This route requires a sign-in session"));
        }
        parts.extensions.insert(login.clone());
        Ok(Self(login))
    }
}

// Match the router's template, never a user-provided path prefix. Account,
// workspace membership and key management require interactive sign-in.
fn key_route(parts: &Parts, panel: bool) -> bool {
    let Some(path) = parts.extensions.get::<MatchedPath>() else {
        return false;
    };
    let path = path.as_str();
    if panel && (path == "/v1/me" || path.starts_with("/v1/me/instances")) {
        return false;
    }
    let read = matches!(parts.method, Method::GET | Method::HEAD);
    match path {
        "/v1/me"
        | "/v1/me/permissions"
        | "/v1/permissions"
        | "/v1/help"
        | "/v1/users/{user_id}"
        | "/v1/users/lookup"
        | "/v1/workspaces/lookup"
        | "/v1/access/audit-log" => read,
        "/v1/users" => read || parts.method == Method::POST,
        // Moving personal instances and changing favorites are owner actions.
        "/v1/me/instances/{id}" if parts.method == Method::PUT => false,
        _ if path.ends_with("/favorite") || path.ends_with("/unfavorite") => false,
        _ => [
            "/v1/me/instances",
            "/v1/instances",
            "/v1/blueprints",
            "/v1/vnodes",
            "/v1/vnode-locations",
        ]
        .iter()
        .any(|base| {
            path == *base
                || path
                    .strip_prefix(base)
                    .is_some_and(|rest| rest.starts_with('/'))
        }),
    }
}
