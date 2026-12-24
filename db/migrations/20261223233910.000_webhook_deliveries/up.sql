CREATE TABLE IF NOT EXISTS webhook_deliveries (
    -- Retries keep the delivery ID. All subscriptions matching one event share its event ID.
    id BIGINT PRIMARY KEY,
    event_id BIGINT NOT NULL,
    subscription_id BIGINT NOT NULL REFERENCES webhook_subscriptions(id) ON DELETE CASCADE,

    -- Snapshot the match so later subscription edits cannot change the message.
    event TEXT NOT NULL CHECK (length(event) > 0),
    filters JSONB NOT NULL CHECK (jsonb_typeof(filters) = 'object'),
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),

    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'delivered', 'failed')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_attempt_at TIMESTAMPTZ,
    last_http_status SMALLINT CHECK (last_http_status BETWEEN 100 AND 599),
    last_error TEXT,

    -- Workers advance this when claiming a delivery so another replica can retry after a crash.
    next_attempt_at TIMESTAMPTZ DEFAULT NOW(),
    delivered_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (event_id, subscription_id),
    CHECK ((state = 'pending') = (next_attempt_at IS NOT NULL)),
    CHECK ((state = 'delivered') = (delivered_at IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS webhook_deliveries_due
    ON webhook_deliveries (next_attempt_at, id) WHERE state = 'pending';

CREATE INDEX IF NOT EXISTS webhook_deliveries_by_subscription
    ON webhook_deliveries (subscription_id, id DESC);
