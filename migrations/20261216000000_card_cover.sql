-- ferrisound's own copy of a card's cover, so showing it needs neither Lyrion
-- nor the site the image came from. `card.image_url` says where it was fetched
-- from: an http(s) URL or `lyrion:<cover id>`. A card with an `image_url` but
-- no row here shows its placeholder; the fetch failed or is still to be done.
CREATE TABLE card_cover (
    card_id TEXT PRIMARY KEY NOT NULL REFERENCES card(id) ON DELETE CASCADE,
    version TEXT NOT NULL,                  -- hash of `image`, for cache busting
    image   BLOB NOT NULL                   -- JPEG
);

-- A cover never outlives the source it was fetched from.
CREATE TRIGGER card_cover_outdated AFTER UPDATE OF image_url ON card
WHEN NEW.image_url IS NOT OLD.image_url
BEGIN
    DELETE FROM card_cover WHERE card_id = NEW.id;
END;
