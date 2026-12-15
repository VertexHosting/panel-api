CREATE TABLE IF NOT EXISTS blueprints (
    id BIGINT PRIMARY KEY,
    identifier TEXT NOT NULL,
    version TEXT NOT NULL,
    name TEXT NOT NULL,
    filename TEXT NOT NULL CHECK (lower(right(filename, 4)) = '.vbp'),
    package BYTEA NOT NULL CHECK (octet_length(package) BETWEEN 1 AND 10000000),
    size_bytes INTEGER GENERATED ALWAYS AS (octet_length(package)) STORED,
    sha256 TEXT GENERATED ALWAYS AS (encode(sha256(package), 'hex')) STORED,
    uploaded_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Packages are already compressed ZIP archives. Let TOAST move them out of line.
ALTER TABLE blueprints ALTER COLUMN package SET STORAGE EXTERNAL;
