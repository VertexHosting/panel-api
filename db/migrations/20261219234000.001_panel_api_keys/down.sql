DELETE FROM instance_menu_imports WHERE actor_id IS NULL;
ALTER TABLE instance_menu_imports
    DROP CONSTRAINT IF EXISTS menu_import_identity,
    DROP COLUMN IF EXISTS panel_api_key_id,
    ALTER COLUMN actor_id SET NOT NULL,
    ALTER COLUMN session_id SET NOT NULL;
DROP TABLE IF EXISTS panel_api_keys;
