DO $$
DECLARE
    create_bit CONSTANT numeric := trunc(power(2::numeric, 144));
    join_bit CONSTANT numeric := trunc(power(2::numeric, 145));
BEGIN
    IF to_regclass('workspaces') IS NOT NULL AND to_regclass('roles') IS NOT NULL THEN
        UPDATE roles SET permissions = permissions
            - mod(div(permissions, create_bit), 2) * create_bit
            - mod(div(permissions, join_bit), 2) * join_bit
        WHERE kind = 'everyone';
    END IF;
END;
$$;

DROP VIEW IF EXISTS workspace_guest_access;
DROP TABLE IF EXISTS workspace_instance_overrides;
DROP TRIGGER IF EXISTS personal_instance_exclusive ON instances;
DROP TABLE IF EXISTS workspace_instances;
DROP FUNCTION IF EXISTS check_workspace_assignment();
DROP TABLE IF EXISTS workspace_members;
DROP TABLE IF EXISTS workspaces;
