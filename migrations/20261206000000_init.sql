-- What a tag plays: shown in the web interface as a card.
CREATE TABLE IF NOT EXISTS card (
    id           TEXT PRIMARY KEY NOT NULL, -- UUID, hyphenated
    title        TEXT NOT NULL,
    subtitle     TEXT,
    image_url    TEXT,                      -- absolute URL or site-relative path
    playback_ref TEXT NOT NULL,             -- opaque, e.g. `playlist_id:7`
    created_at   TEXT NOT NULL DEFAULT (datetime('now'))
);

-- RFID tags linked to a card. A tag belongs to at most one card; unknown tags
-- aren't stored.
CREATE TABLE IF NOT EXISTS card_tag (
    uid     TEXT PRIMARY KEY NOT NULL,      -- normalised TagUid
    card_id TEXT NOT NULL REFERENCES card(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS card_tag_card_id ON card_tag(card_id);

-- A tag reader's configuration. What it reports (online, current tag) is
-- runtime-only: readers resend their full state on every (re)connect.
CREATE TABLE IF NOT EXISTS reader (
    id          TEXT PRIMARY KEY NOT NULL,   -- UUID, hyphenated
    label       TEXT NOT NULL,
    token_hash  BLOB NOT NULL UNIQUE,        -- SHA-256 of the reader's bearer token
    player_id   TEXT NOT NULL                -- Lyrion player to play on
);
