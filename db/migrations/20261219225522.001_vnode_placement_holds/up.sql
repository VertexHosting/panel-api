-- A remote create can be accepted before its resources appear in host stats.
CREATE TABLE IF NOT EXISTS vnode_placement_holds (
    vnode_id BIGINT PRIMARY KEY REFERENCES vnodes(id) ON DELETE CASCADE,
    instance_id BIGINT NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL
);
