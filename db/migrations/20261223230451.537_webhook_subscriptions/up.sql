CREATE TABLE IF NOT EXISTS webhook_subscriptions (
    id BIGINT PRIMARY KEY,
    webhook_id BIGINT NOT NULL REFERENCES webhooks(id) ON DELETE CASCADE,

    event TEXT NOT NULL,
    filters JSONB NOT NULL DEFAULT '{}'::jsonb
        CHECK (jsonb_typeof(filters) = 'object'),

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (webhook_id, event, filters)
)