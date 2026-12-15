CREATE TABLE IF NOT EXISTS instance_primary_applications (
    instance_id BIGINT PRIMARY KEY REFERENCES instances(id) ON DELETE CASCADE,
    application_id TEXT NOT NULL CHECK (application_id ~ '^[0-9a-f]{32}$')
);

CREATE TABLE IF NOT EXISTS instance_allocation_names (
    instance_id BIGINT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
    forward_name TEXT NOT NULL,
    device_key TEXT NOT NULL,
    display_name TEXT NOT NULL CHECK (length(display_name) BETWEEN 1 AND 64),
    PRIMARY KEY (instance_id, forward_name)
);
