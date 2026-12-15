CREATE TABLE IF NOT EXISTS users (
    id BIGINT PRIMARY KEY,
    username TEXT NOT NULL CHECK(length(username) BETWEEN 2 AND 100),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 3 AND 200),
    email TEXT NOT NULL CHECK (length(email) BETWEEN 5 AND 254),
    password_hash TEXT,
    email_verified_at TIMESTAMPTZ,
    acc_disabled_at TIMESTAMPTZ,
    acc_disabled_reason TEXT,
    deleted_at TIMESTAMPTZ,
    accepted_tos_version TEXT,
    accepted_tos_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (
        (accepted_tos_version IS NULL) =
        (accepted_tos_at IS NULL)
    )
);

CREATE UNIQUE INDEX IF NOT EXISTS users_email_unique
    ON users (LOWER(email));

CREATE UNIQUE INDEX IF NOT EXISTS users_username_unique
    ON users (LOWER(username));