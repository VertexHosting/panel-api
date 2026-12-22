-- Both the list and the single-instance lookup use this visibility check.
-- $1 is the viewer's user ID, $2 allows panel-wide admin access.
SELECT
    i.id,
    i.vnode_id,
    i.remote_id,
    i.name,
    i.kind,
    i.owner_id,
    u.username,
    u.name AS owner_name,
    n.label,
    n.maintenance_mode,
    w.id AS workspace_id,
    w.name AS workspace_name,
    w.owner_id AS workspace_owner,
    g.permissions,
    g.allowed,
    g.denied,
    f.instance_id IS NOT NULL AS is_favorite,
    i.suspended_at IS NOT NULL AS suspended
FROM instances i
JOIN vnodes n ON n.id = i.vnode_id
LEFT JOIN users u ON u.id = i.owner_id AND u.deleted_at IS NULL
LEFT JOIN workspace_instances wi ON wi.instance_id = i.id
LEFT JOIN workspaces w ON w.id = wi.workspace_id
LEFT JOIN workspace_guest_access g ON g.instance_id = i.id AND g.user_id = $1
LEFT JOIN instance_favorites f ON f.instance_id = i.id AND f.user_id = $1
WHERE ($2::boolean OR i.owner_id = $1 OR w.owner_id = $1 OR g.user_id IS NOT NULL)
