CREATE TABLE IF NOT EXISTS snowflake_worker_leases (
    worker_id SMALLINT PRIMARY KEY CHECK (worker_id BETWEEN 0 AND 1023),
    owner_id UUID,
    expires_at TIMESTAMPTZ NOT NULL DEFAULT '-infinity',
    reserved_until_ms BIGINT NOT NULL DEFAULT 0 CHECK (reserved_until_ms >= 0)
);

INSERT INTO snowflake_worker_leases (worker_id)
SELECT generate_series(0, 1023)
ON CONFLICT (worker_id) DO NOTHING;
