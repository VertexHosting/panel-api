CREATE TABLE IF NOT EXISTS instance_favorites (
    instance_id BIGINT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, instance_id)
)