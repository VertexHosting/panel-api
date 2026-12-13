use crate::services::health::HealthService;
use sqlx::PgPool;

#[derive(Clone)]
pub struct AppState {
    pub health: HealthService,
}

impl AppState {
    pub fn new(pool: PgPool) -> Self {
        Self {
            health: HealthService { pool },
        }
    }
}
