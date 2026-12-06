//! SQLite schema. Migrations are applied in order and tracked with
//! `PRAGMA user_version`, so an existing library is upgraded in place.

pub const SCHEMA_VERSION: i64 = 2;

pub const MIGRATION_1: &str = r#"
CREATE TABLE IF NOT EXISTS folders (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    parent_id   TEXT REFERENCES folders(id) ON DELETE CASCADE,
    created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sources (
    id              TEXT PRIMARY KEY,
    display_name    TEXT NOT NULL,
    original_path   TEXT NOT NULL,
    format          TEXT NOT NULL,
    size_bytes      INTEGER NOT NULL DEFAULT 0,
    modified_at     TEXT,
    content_hash    TEXT,
    encoding        TEXT,
    delimiter       TEXT,
    status          TEXT NOT NULL DEFAULT 'ready',
    can_write       INTEGER NOT NULL DEFAULT 0,
    read_only_reason TEXT,
    favorite        INTEGER NOT NULL DEFAULT 0,
    folder_id       TEXT REFERENCES folders(id) ON DELETE SET NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    last_synced_at  TEXT
);
CREATE UNIQUE INDEX IF NOT EXISTS ux_sources_path ON sources(original_path);
CREATE INDEX IF NOT EXISTS ix_sources_folder ON sources(folder_id);

CREATE TABLE IF NOT EXISTS collections (
    id          TEXT PRIMARY KEY,
    source_id   TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    kind        TEXT NOT NULL,
    ordinal     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS ix_collections_source ON collections(source_id);

CREATE TABLE IF NOT EXISTS datasets (
    id              TEXT PRIMARY KEY,
    collection_id   TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    source_id       TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    kind            TEXT NOT NULL DEFAULT 'table',
    ordinal         INTEGER NOT NULL DEFAULT 0,
    row_count       INTEGER NOT NULL DEFAULT 0,
    field_count     INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    UNIQUE(collection_id, name)
);
CREATE INDEX IF NOT EXISTS ix_datasets_source ON datasets(source_id);

CREATE TABLE IF NOT EXISTS fields (
    id          TEXT PRIMARY KEY,
    dataset_id  TEXT NOT NULL REFERENCES datasets(id) ON DELETE CASCADE,
    key         TEXT NOT NULL,
    label       TEXT NOT NULL,
    ordinal     INTEGER NOT NULL,
    value_type  TEXT NOT NULL DEFAULT 'text',
    hidden      INTEGER NOT NULL DEFAULT 0,
    UNIQUE(dataset_id, key)
);
CREATE INDEX IF NOT EXISTS ix_fields_dataset ON fields(dataset_id);

CREATE TABLE IF NOT EXISTS records (
    id          TEXT PRIMARY KEY,
    dataset_id  TEXT NOT NULL REFERENCES datasets(id) ON DELETE CASCADE,
    source_row  INTEGER,
    ordinal     INTEGER NOT NULL,
    raw_json    TEXT,
    updated_at  TEXT NOT NULL,
    dirty       INTEGER NOT NULL DEFAULT 0,
    UNIQUE(dataset_id, ordinal)
);
CREATE INDEX IF NOT EXISTS ix_records_dataset ON records(dataset_id, ordinal);
CREATE INDEX IF NOT EXISTS ix_records_dirty ON records(dirty) WHERE dirty = 1;

CREATE TABLE IF NOT EXISTS record_values (
    record_id   TEXT NOT NULL REFERENCES records(id) ON DELETE CASCADE,
    field_id    TEXT NOT NULL REFERENCES fields(id) ON DELETE CASCADE,
    text_value  TEXT,
    norm_value  TEXT,
    value_type  TEXT NOT NULL DEFAULT 'text',
    PRIMARY KEY(record_id, field_id)
);
CREATE INDEX IF NOT EXISTS ix_values_field ON record_values(field_id);
CREATE INDEX IF NOT EXISTS ix_values_norm ON record_values(norm_value);

CREATE TABLE IF NOT EXISTS import_jobs (
    id          TEXT PRIMARY KEY,
    plan_json   TEXT,
    state       TEXT NOT NULL,
    total_records INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    finished_at TEXT,
    detail      TEXT
);

CREATE TABLE IF NOT EXISTS export_jobs (
    id          TEXT PRIMARY KEY,
    format      TEXT NOT NULL,
    destination TEXT NOT NULL,
    rows        INTEGER NOT NULL DEFAULT 0,
    state       TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    finished_at TEXT,
    detail      TEXT
);

CREATE TABLE IF NOT EXISTS saved_filters (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    query       TEXT NOT NULL,
    options_json TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS operation_history (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,
    description TEXT NOT NULL,
    source_id   TEXT,
    dataset_id  TEXT,
    record_id   TEXT,
    status      TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    detail      TEXT
);
CREATE INDEX IF NOT EXISTS ix_history_created ON operation_history(created_at DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS backups (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL,
    label       TEXT NOT NULL,
    path        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    size_bytes  INTEGER NOT NULL DEFAULT 0,
    verified    INTEGER NOT NULL DEFAULT 0,
    schema_version INTEGER NOT NULL DEFAULT 0
);

CREATE VIRTUAL TABLE IF NOT EXISTS record_search USING fts5(
    record_id UNINDEXED,
    dataset_id UNINDEXED,
    source_id UNINDEXED,
    dataset_name,
    content,
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

pub const MIGRATION_2: &str = r#"
-- Per-dataset import provenance needed for safe source write-back:
-- the in-source selector (worksheet / JSON record path / table ...) and a
-- small JSON blob with encoding, delimiter and header presence.
ALTER TABLE datasets ADD COLUMN selector TEXT;
ALTER TABLE datasets ADD COLUMN import_meta TEXT;
"#;

pub fn migrations() -> &'static [(i64, &'static str)] {
    &[(1, MIGRATION_1), (2, MIGRATION_2)]
}
