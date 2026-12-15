use crate::services::Services;
use std::sync::Arc;

pub type AppState = Arc<AppStateInner>;

pub struct AppStateInner {
    pub services: Services,
}

pub fn new(services: Services) -> AppState {
    Arc::new(AppStateInner { services })
}
