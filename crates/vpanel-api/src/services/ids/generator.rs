use super::IdError;
use snowflaked::Snowflake;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

// 2026-01-01 UTC. Never change after persisting IDs.
const EPOCH_MS: i64 = 1_767_225_600_000;

const TIMESTAMP_LIMIT: i64 = 1 << 41;

const SEQUENCE_LIMIT: u16 = 1 << 12;

pub(super) struct Generator {
    worker_id: i16,
    start_ms: i64,
    reserved_until_ms: i64,
    deadline: Instant,
    active: bool,
    last_ms: i64,
    sequence: u16,
}

impl Generator {
    pub(super) fn new(
        worker_id: i16,
        start_ms: i64,
        reserved_until_ms: i64,
        deadline: Instant,
    ) -> Self {
        Self {
            worker_id,
            start_ms,
            reserved_until_ms,
            deadline,
            active: true,
            last_ms: 0,
            sequence: 0,
        }
    }

    pub(super) fn next(&mut self) -> Result<i64, IdError> {
        // 1. Check ownership before advancing the local generator.
        self.ensure_active()?;

        // 2. Keep every generated timestamp inside the database reservation.
        let now_ms = current_timestamp_ms()?;
        let timestamp = self.validate_timestamp(now_ms)?;
        let sequence = self.next_sequence(now_ms)?;

        // 3. Commit the sequence only after all checks succeed.
        self.last_ms = now_ms;
        self.sequence = sequence;

        // The crate's built-in generator panics on clock rollback and spins on
        // sequence exhaustion. Use its layout with our checked components instead.
        Ok(i64::from_parts(
            timestamp,
            self.worker_id as u64,
            u64::from(sequence),
        ))
    }

    pub(super) fn renew_reservation(
        &mut self,
        reserved_until_ms: i64,
        deadline: Instant,
    ) -> Result<(), IdError> {
        // A delayed renewal must never revive an already expired generator.
        self.ensure_active()?;

        self.reserved_until_ms = reserved_until_ms;
        self.deadline = deadline;

        Ok(())
    }

    pub(super) fn invalidate(&mut self) {
        self.active = false;
    }

    fn ensure_active(&mut self) -> Result<(), IdError> {
        if !self.active || Instant::now() >= self.deadline {
            self.invalidate();

            return Err(IdError::LeaseLost);
        }

        Ok(())
    }

    fn validate_timestamp(&self, now_ms: i64) -> Result<u64, IdError> {
        if now_ms < self.start_ms || now_ms < self.last_ms || now_ms > self.reserved_until_ms {
            return Err(IdError::Clock);
        }

        let timestamp = now_ms.checked_sub(EPOCH_MS).ok_or(IdError::Clock)?;

        if !(0..TIMESTAMP_LIMIT).contains(&timestamp) {
            return Err(IdError::Clock);
        }

        Ok(timestamp as u64)
    }

    fn next_sequence(&self, now_ms: i64) -> Result<u16, IdError> {
        if now_ms != self.last_ms {
            return Ok(0);
        }

        let sequence = self.sequence + 1;

        if sequence >= SEQUENCE_LIMIT {
            return Err(IdError::SequenceExhausted);
        }

        Ok(sequence)
    }
}

fn current_timestamp_ms() -> Result<i64, IdError> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| IdError::Clock)?;

    i64::try_from(elapsed.as_millis()).map_err(|_| IdError::Clock)
}
