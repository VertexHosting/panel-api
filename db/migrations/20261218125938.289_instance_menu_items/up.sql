CREATE TABLE IF NOT EXISTS instance_menu_items (
    id BIGINT PRIMARY KEY,
    menu_id BIGINT NOT NULL REFERENCES instance_menus(id) ON DELETE CASCADE,

    name TEXT CHECK (length(name) BETWEEN 1 AND 50),
    description TEXT CHECK (length(description) <= 1000),
    position INT NOT NULL CHECK (position >= 0),
    script TEXT CHECK (octet_length(script) BETWEEN 1 AND 262144),
    timeout_seconds INT NOT NULL DEFAULT 30 CHECK (timeout_seconds BETWEEN 1 AND 300),
    options JSONB NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(options) = 'object'),

    type TEXT NOT NULL CHECK (type IN (
        'input_int', 'input_str', 'select', 'bool', 'slider', 'button',
        'label', 'readonly', 'progress', 'badge', 'separator'
    )),
    accent_color TEXT CHECK (accent_color ~ '^[0-9a-fA-F]{6}$'),
    confirm BOOL NOT NULL DEFAULT FALSE,
    confirmation_msg TEXT CHECK (length(confirmation_msg) <= 500),
    destructive BOOL NOT NULL DEFAULT FALSE,

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    CHECK (type = 'separator' OR name IS NOT NULL),
    CHECK (
        CASE WHEN type IN ('label', 'separator') THEN script IS NULL
             ELSE script IS NOT NULL
        END
    ),
    CHECK (NOT destructive OR confirm)
);
