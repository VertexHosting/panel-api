CREATE TABLE IF NOT EXISTS vnode_allocation_aliases (
    vnode_id BIGINT NOT NULL REFERENCES vnodes(id) ON DELETE CASCADE,
    listen_address INET NOT NULL,
    public_address TEXT NOT NULL CHECK (length(public_address) BETWEEN 1 AND 253),
    PRIMARY KEY (vnode_id, listen_address),
    CHECK (masklen(listen_address) = CASE family(listen_address) WHEN 4 THEN 32 ELSE 128 END)
);
