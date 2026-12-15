pub mod login;
pub mod register;
pub mod validation;
pub mod verification;

use crate::{
    integrations::mail::MailService,
    security::passwords::PasswordService,
    services::{ids::IdService, rate_limits::RateLimitService},
};
use sqlx::PgPool;

pub use super::{accounts::ensure_available, error::Error};

#[derive(Clone)]
pub struct AuthService {
    pool: PgPool,
    ids: IdService,
    pub(super) passwords: PasswordService,
    mail: MailService,
    pub(super) limits: RateLimitService,
}

impl AuthService {
    pub fn new(
        pool: PgPool,
        ids: IdService,
        passwords: PasswordService,
        mail: MailService,
        limits: RateLimitService,
    ) -> Self {
        Self {
            pool,
            ids,
            passwords,
            mail,
            limits,
        }
    }
}
