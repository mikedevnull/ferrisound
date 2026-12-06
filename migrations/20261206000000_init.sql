CREATE TABLE IF NOT EXISTS reader (
    id          TEXT PRIMARY KEY,
    label       TEXT,
    target      TEXT    NOT NULL,
    state       INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT    NOT NULL DEFAULT (datetime('now')),
    updated_at  TEXT    NOT NULL DEFAULT (datetime('now'))
);
