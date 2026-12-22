use crate::services::Services;
use std::sync::Arc;

pub type AppState = Arc<AppStateInner>;

pub struct AppStateInner {
    pub services: Services,
    pub trusted_proxies: Vec<ipnet::IpNet>,
}

pub fn new(services: Services, trusted_proxies: Vec<ipnet::IpNet>) -> AppState {
    Arc::new(AppStateInner {
        services,
        trusted_proxies,
    })
}
