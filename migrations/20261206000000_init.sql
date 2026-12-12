-- A configured RFID tag and what it plays.
CREATE TABLE IF NOT EXISTS tag (
    id             TEXT PRIMARY KEY NOT NULL, -- UUID, hyphenated
    uid            TEXT NOT NULL UNIQUE,     -- RFID tag UID as reported by the reader
    title          TEXT NOT NULL,
    subtitle       TEXT,
    image_url      TEXT,
    playback_ref   TEXT NOT NULL,            -- opaque, interpreted by the backend (e.g. `album_id:42`)
    created_at     TEXT NOT NULL DEFAULT (datetime('now'))
);

-- A tag reader's configuration. What it reports (online, current tag) is
-- runtime-only: readers resend their full state on every (re)connect.
CREATE TABLE IF NOT EXISTS reader (
    id          TEXT PRIMARY KEY NOT NULL,   -- UUID, hyphenated
    label       TEXT NOT NULL,
    token_hash  BLOB NOT NULL UNIQUE,        -- SHA-256 of the reader's bearer token
    player_id   TEXT NOT NULL                -- Lyrion player to play on
);
