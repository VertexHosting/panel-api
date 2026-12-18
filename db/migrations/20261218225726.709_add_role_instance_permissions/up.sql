-- Only backfill when adding the column. A later replay must preserve edits
-- to @everyone, including a deliberately empty customer permission mask.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_attribute
        WHERE attrelid = 'roles'::regclass
            AND attname = 'instance_permissions' AND NOT attisdropped
    ) THEN
        -- Earlier upgrades may have touched roles in this same startup transaction.
        SET CONSTRAINTS roles_position_integrity IMMEDIATE;
        ALTER TABLE roles ADD COLUMN instance_permissions NUMERIC NOT NULL DEFAULT 0
            CHECK (instance_permissions >= 0 AND scale(instance_permissions) = 0
                AND instance_permissions < power(2::numeric, 4096));
        SET CONSTRAINTS roles_position_integrity DEFERRED;

        -- The original customer actions, excluding delete and provisioning.
        UPDATE roles SET instance_permissions = (
            SELECT trunc(sum(power(2::numeric, flag)))
            FROM unnest(ARRAY[
                112, 117, 118, 123, 124, 125, 126, 127, 128, 129, 130,
                131, 132, 133, 134, 137, 139, 140, 141, 142, 143
            ]) AS flags(flag)
        ) WHERE kind = 'everyone';
    END IF;
END;
$$;
