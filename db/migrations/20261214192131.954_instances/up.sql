CREATE TABLE IF NOT EXISTS instances (
    id BIGINT PRIMARY KEY,
    vnode_id BIGINT NOT NULL REFERENCES vnodes(id) ON DELETE RESTRICT,
    remote_id TEXT NOT NULL CHECK (remote_id ~ '^[0-9a-f]{32}$'),
    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    kind TEXT CHECK (kind IN ('container', 'virtual-machine')),
    owner_id BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (vnode_id, remote_id)
);

CREATE INDEX IF NOT EXISTS instances_by_owner ON instances (owner_id, id DESC)
    WHERE owner_id IS NOT NULL;
