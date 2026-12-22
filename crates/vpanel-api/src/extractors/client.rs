use crate::{response::ApiError, state::AppState};
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{header, request::Parts},
};
use std::net::{IpAddr, SocketAddr};
use std::sync::Once;

static LOOPBACK_WARNING: Once = Once::new();

pub struct Client {
    pub ip: String,
    pub user_agent: Option<String>,
}

impl Client {
    fn resolve_ip(parts: &Parts, state: &AppState) -> Result<IpAddr, ApiError> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .ok_or(ApiError::Internal)?;
        let ip = peer.0.ip().to_canonical();
        let trusted = |ip: &IpAddr| state.trusted_proxies.iter().any(|net| net.contains(ip));
        if !trusted(&ip) {
            return Ok(ip);
        }

        // Walk from the nearest proxy outwards. Anything beyond the first client is untrusted.
        for header in parts.headers.get_all("x-forwarded-for").iter().rev() {
            let chain = header
                .to_str()
                .map_err(|_| ApiError::BadRequest("Invalid forwarded IP"))?;
            for value in chain.rsplit(',') {
                let address = value
                    .trim()
                    .parse::<IpAddr>()
                    .map_err(|_| ApiError::BadRequest("Invalid forwarded IP"))?
                    .to_canonical();
                if !trusted(&address) {
                    return Ok(address);
                }
            }
        }
        Err(ApiError::BadRequest(
            "Trusted proxy did not supply a client IP",
        ))
    }
}

impl FromRequestParts<AppState> for Client {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let ip = Self::resolve_ip(parts, state)?;

        if ip.is_loopback() {
            LOOPBACK_WARNING.call_once(|| {
                tracing::warn!(
                    "Client IP resolves to localhost. Check your TRUSTED_PROXIES configuration."
                );
            });
        }
        let ip = ip.to_string();

        let user_agent = parts
            .headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.chars().take(512).collect());

        Ok(Self { ip, user_agent })
    }
}
