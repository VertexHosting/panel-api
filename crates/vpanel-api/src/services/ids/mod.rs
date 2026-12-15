mod error;
mod generator;
mod lease;

use self::generator::Generator;
use sqlx::PgPool;
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Instant,
};

pub use self::{error::Error as IdError, lease::WorkerLease};

/// All clones share the lease and sequence; never construct a generator per request.
#[derive(Clone)]
pub struct IdService {
    generator: Arc<Mutex<Generator>>,
}

impl IdService {
    pub async fn acquire(pool: PgPool) -> Result<(Self, WorkerLease), IdError> {
        WorkerLease::acquire(pool).await
    }

    /// Generate an ID only while this process holds a valid worker lease.
    pub fn next(&self) -> Result<i64, IdError> {
        self.lock_generator()?.next()
    }

    fn new(generator: Generator) -> Self {
        Self {
            generator: Arc::new(Mutex::new(generator)),
        }
    }

    fn renew_reservation(&self, reserved_until_ms: i64, deadline: Instant) -> Result<(), IdError> {
        self.lock_generator()?
            .renew_reservation(reserved_until_ms, deadline)
    }

    fn invalidate(&self) {
        if let Ok(mut generator) = self.generator.lock() {
            generator.invalidate();
        }
    }

    fn lock_generator(&self) -> Result<MutexGuard<'_, Generator>, IdError> {
        self.generator.lock().map_err(|_| IdError::Poisoned)
    }

    #[cfg(test)]
    pub fn unavailable() -> Self {
        let mut generator = Generator::new(0, 0, 0, Instant::now());
        generator.invalidate();

        Self::new(generator)
    }
}
