-- Only seed grants when workspaces first become available. A replay must
-- preserve later edits to @everyone and never carry into adjacent bits.
DO $$
DECLARE
    create_bit CONSTANT numeric := trunc(power(2::numeric, 144));
    join_bit CONSTANT numeric := trunc(power(2::numeric, 145));
BEGIN
    IF to_regclass('workspaces') IS NULL THEN
        UPDATE roles SET permissions = permissions
            + (1 - mod(div(permissions, create_bit), 2)) * create_bit
            + (1 - mod(div(permissions, join_bit), 2)) * join_bit
        WHERE kind = 'everyone';
    END IF;
END;
$$;

CREATE TABLE IF NOT EXISTS workspaces (
    id BIGINT PRIMARY KEY,
    owner_id BIGINT NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    name TEXT NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 100),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS workspaces_owner_name ON workspaces (owner_id, lower(name));

-- Keep existing personal assignments intact. A guest has at most one workspace.
CREATE TABLE IF NOT EXISTS workspace_instances (
    instance_id BIGINT PRIMARY KEY REFERENCES instances(id) ON DELETE CASCADE,
    workspace_id BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE RESTRICT,
    UNIQUE (workspace_id, instance_id)
);

CREATE INDEX IF NOT EXISTS workspace_instances_inventory ON workspace_instances (workspace_id, instance_id DESC);

CREATE OR REPLACE FUNCTION check_workspace_assignment() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_TABLE_NAME = 'workspace_instances' THEN
        IF (SELECT owner_id FROM instances WHERE id = NEW.instance_id FOR UPDATE) IS NOT NULL THEN
            RAISE EXCEPTION 'Instance is assigned to a user' USING ERRCODE = '23514';
        END IF;
    ELSIF NEW.owner_id IS NOT NULL AND EXISTS (
        SELECT FROM workspace_instances WHERE instance_id = NEW.id
    ) THEN
        RAISE EXCEPTION 'Instance is assigned to a workspace' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE TRIGGER workspace_instance_exclusive
BEFORE INSERT OR UPDATE ON workspace_instances
FOR EACH ROW EXECUTE FUNCTION check_workspace_assignment();

CREATE OR REPLACE TRIGGER personal_instance_exclusive
BEFORE UPDATE OF owner_id ON instances
FOR EACH ROW EXECUTE FUNCTION check_workspace_assignment();

-- An invitation becomes an active membership only when its recipient accepts.
CREATE TABLE IF NOT EXISTS workspace_members (
    id BIGINT PRIMARY KEY,
    workspace_id BIGINT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    permissions NUMERIC NOT NULL CHECK (
        permissions >= 0 AND scale(permissions) = 0 AND permissions < power(2::numeric, 4096)
    ),
    invited_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    invited_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT now() + interval '7 days',
    accepted_at TIMESTAMPTZ,
    UNIQUE (workspace_id, user_id)
);

CREATE INDEX IF NOT EXISTS workspace_members_by_user ON workspace_members (user_id, workspace_id);

-- Both sides of an override must belong to this exact workspace.
CREATE TABLE IF NOT EXISTS workspace_instance_overrides (
    workspace_id BIGINT NOT NULL,
    instance_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    allowed NUMERIC NOT NULL CHECK (allowed >= 0 AND scale(allowed) = 0 AND allowed < power(2::numeric,4096)),
    denied NUMERIC NOT NULL CHECK (denied >= 0 AND scale(denied) = 0 AND denied < power(2::numeric,4096)),
    PRIMARY KEY (workspace_id, user_id, instance_id),
    FOREIGN KEY (workspace_id, user_id) REFERENCES workspace_members(workspace_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, instance_id) REFERENCES workspace_instances(workspace_id, instance_id) ON DELETE CASCADE
);

-- Filter visibility before pagination, including explicit grants to just one guest.
-- Bit 112 is instances.view. Use integer division to preserve large bitfields.
CREATE OR REPLACE VIEW workspace_guest_access AS
SELECT wi.instance_id, m.user_id, m.permissions::text AS permissions,
       coalesce(o.allowed, 0)::text AS allowed, coalesce(o.denied, 0)::text AS denied
FROM workspace_instances wi
JOIN workspace_members m ON m.workspace_id = wi.workspace_id AND m.accepted_at IS NOT NULL
LEFT JOIN workspace_instance_overrides o
    ON o.workspace_id = wi.workspace_id AND o.user_id = m.user_id AND o.instance_id = wi.instance_id
WHERE mod(div(coalesce(o.denied, 0), power(2::numeric,112)), 2) = 0 AND (
    mod(div(m.permissions, power(2::numeric,112)), 2) = 1 OR
    mod(div(coalesce(o.allowed, 0), power(2::numeric,112)), 2) = 1
);
