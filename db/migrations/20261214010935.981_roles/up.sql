CREATE TABLE IF NOT EXISTS roles (
    id BIGINT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    description TEXT CHECK (length(description) BETWEEN 1 AND 5000),
    color_hex TEXT CHECK (color_hex ~ '^[0-9A-Fa-f]{6}$'),
    kind TEXT NOT NULL DEFAULT 'custom' CHECK (kind IN ('owner', 'everyone', 'custom')),
    position INTEGER NOT NULL CHECK (position >= 0),
    permissions NUMERIC NOT NULL DEFAULT 0
        CHECK (permissions >= 0 AND scale(permissions) = 0 AND permissions < power(2::numeric, 4096)),

    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    UNIQUE (position) DEFERRABLE INITIALLY DEFERRED,
    CHECK (kind != 'owner' OR (permissions = 1 AND position = 0)),
    CHECK (kind != 'everyone' OR mod(permissions, 2) = 0)
);

CREATE UNIQUE INDEX IF NOT EXISTS roles_system_kind_unique ON roles (kind) WHERE kind != 'custom';

CREATE TABLE IF NOT EXISTS user_roles (
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role_id BIGINT NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    assigned_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    assigned_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    PRIMARY KEY (user_id, role_id)
);

CREATE INDEX IF NOT EXISTS user_roles_role_id_idx ON user_roles (role_id, user_id);

CREATE TABLE IF NOT EXISTS access_audit_log (
    id BIGINT PRIMARY KEY,
    actor_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    target_user_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    role_id BIGINT,
    action TEXT NOT NULL,
    metadata JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS access_audit_log_actor_idx ON access_audit_log (actor_id, id DESC);
CREATE INDEX IF NOT EXISTS access_audit_log_target_idx ON access_audit_log (target_user_id, id DESC);

-- Validate the final layout, allowing temporary duplicates while a transaction moves roles.
CREATE OR REPLACE FUNCTION validate_role_positions() RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    role_count INTEGER;
    lowest_position INTEGER;
    highest_position INTEGER;
BEGIN
    SELECT count(*), min(position), max(position)
    INTO role_count, lowest_position, highest_position
    FROM roles;

    IF role_count < 2 OR lowest_position != 0 OR highest_position != role_count - 1 THEN
        RAISE EXCEPTION 'Role positions must be contiguous starting at zero' USING ERRCODE = '23514';
    END IF;

    IF NOT EXISTS (SELECT 1 FROM roles WHERE kind = 'owner' AND position = 0)
        OR NOT EXISTS (SELECT 1 FROM roles WHERE kind = 'everyone' AND position = role_count - 1) THEN
        RAISE EXCEPTION 'Owner must be first and everyone must be last' USING ERRCODE = '23514';
    END IF;

    RETURN NULL;
END;
$$;

-- PostgreSQL cannot replace a constraint trigger in place.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_trigger
        WHERE tgrelid = 'roles'::regclass AND tgname = 'roles_position_integrity'
    ) THEN
        CREATE CONSTRAINT TRIGGER roles_position_integrity
            AFTER INSERT OR UPDATE OR DELETE ON roles
            DEFERRABLE INITIALLY DEFERRED
            FOR EACH ROW EXECUTE FUNCTION validate_role_positions();
    END IF;
END;
$$;
