mod credentials;
mod update;

use crate::{
    db::auth::users,
    security::passwords::PasswordService,
    services::{
        auth::{Error, ensure_available},
        rate_limits::RateLimitService,
        sessions::Principal,
    },
};
use sqlx::PgPool;

pub use self::update::Input as UpdateInput;
pub use users::User;

#[derive(Clone)]
pub struct ProfileService {
    pool: PgPool,
    passwords: PasswordService,
    limits: RateLimitService,
}

impl ProfileService {
    pub fn new(pool: PgPool, passwords: PasswordService, limits: RateLimitService) -> Self {
        Self {
            pool,
            passwords,
            limits,
        }
    }

    pub async fn get(&self, principal: &Principal) -> Result<User, Error> {
        let user = users::by_id(&self.pool, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&user)?;

        Ok(user)
    }
}
