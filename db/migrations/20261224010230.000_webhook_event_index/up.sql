-- Dispatch looks up one event across every endpoint.
CREATE INDEX IF NOT EXISTS webhook_subscriptions_by_event
    ON webhook_subscriptions (event, webhook_id, id);
