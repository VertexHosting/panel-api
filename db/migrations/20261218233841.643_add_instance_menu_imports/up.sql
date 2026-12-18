-- Only keep script bodies while the matching vNode installation is pending.
CREATE TABLE IF NOT EXISTS instance_menu_imports (
    instance_id BIGINT PRIMARY KEY REFERENCES instances(id) ON DELETE CASCADE,
    attempt TEXT NOT NULL CHECK (attempt ~ '^[0-9a-f]{32}$'),
    actor_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    session_id BIGINT NOT NULL,
    admin BOOLEAN NOT NULL,
    revision TEXT NOT NULL,
    menus JSONB,
    state TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'applied', 'skipped')),
    check_after TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK ((state = 'pending') = (menus IS NOT NULL))
);

CREATE INDEX IF NOT EXISTS instance_menu_imports_due
    ON instance_menu_imports (check_after) WHERE state = 'pending';
