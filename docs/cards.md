# Cards and tags

How ferrisound connects RFID tags with music. Read this before you change
anything about cards, tags or what a reader shows.

> **Status:** Implemented: cards, playlist picker, linking tags, and playing,
> pausing and resuming cards as their tags come and go.

## Words

| Word | Meaning |
|---|---|
| **Tag** | The physical RFID thing: a card, sticker or figure. It has a UID, and readers report it. See [reader protocol](reader-protocol.md). |
| **Card** | What the server stores: a title, subtitle and image, and what to play. You see cards in the web interface. |

You **link** a tag to a card. Putting the tag on a reader then plays the card.

## Model

- A card doesn't need a tag. You can create cards first and link tags later.
- A card can have any number of tags, for example two copies of the same card
  in different rooms.
- A tag is linked to at most one card, so putting it on a reader is never
  ambiguous.
- The server stores links only. It has no list of tags that aren't linked: you
  see an unknown tag only while it is on a reader.

```sql
card(id, title, subtitle?, image_url?, playback_ref, created_at)
card_tag(uid PRIMARY KEY, card_id → card ON DELETE CASCADE)
```

`playback_ref` is opaque to everything except the Lyrion client, for example
`playlist_id:7`.

## What a card plays

Version 1 plays **Lyrion playlists**. Albums and artists come later.

Each kind of content has its own **picker**. A picker lets you choose something
from the library and returns a pick:

```
Pick { playback_ref, title, subtitle?, image_url? }
```

The rest is the same for all kinds of content: the card form, saving, and
linking tags. A new kind of content only needs a new picker.

- **Playlist picker:** loads all playlists with one Lyrion request. You filter
  them in the browser.
- **Later:** an album picker (by artist or search) and an artist picker. The
  create page will then ask "What should it play?" with one tab per kind.

A generic browser for the Lyrion library is deliberately not planned.

## Title, subtitle and image

- A card copies them from the pick when it is created. You can edit them
  afterwards.
- **Change playlist** uses the picker again and always overwrites title,
  subtitle and image with the new pick.
- The image is an optional URL. A card without one shows one of the placeholder
  images bundled with ferrisound. Which one is derived from the card's id, so it
  never changes and a grid of cards doesn't look all the same. Nothing is
  stored. There are no image uploads.
- Lyrion playlists usually have no artwork, so most playlist cards start with
  the placeholder.

## Pages

### Cards (`/cards/`)

- All cards as a grid, sorted by title. Each shows image, title, subtitle and how
  many tags are linked. Clicking a card opens it.
- **New card** starts the create flow without a tag.
- A banner lists the unknown tags that are on readers right now, and updates
  itself:
  *"Unknown tag 04E1… on Living room — [Create card] [Link to existing card]"*.

### Creating a card

1. Pick a playlist.
2. Check the prefilled form: title (required), subtitle, image URL.
3. **Save** creates the card and opens its page.

If you started from an unknown tag ([Create card] in the banner or on a reader),
that tag is linked on save.

### A card (`/cards/{id}`)

One page to view and edit a card:

- The form with title, subtitle and image URL.
- **Change playlist**.
- **Tags**: the linked tags, each with [Unlink], which needs no confirmation.
  Below them, the tags on readers right now, which updates itself:
  - Unknown tag: [Link]
  - Tag of another card: *"belongs to Bedtime songs"* — [Move here], with a
    confirmation
  - Tag of this card: marked as linked
- **Delete**, with a confirmation that says how many tags are linked. The tags
  become unknown again.

### Readers

A reader's status shows the card of the tag on it: the card title with the UID
in small text underneath. For an unknown tag it shows *"Unknown tag 04E1…"* and
[Create card].

## Playing

Each reader plays on the Lyrion player configured for it.

| Event | What happens |
|---|---|
| A linked tag is put on | Its card plays from the start |
| The tag is taken off | The player pauses |
| A tag of the same card is put back | The player resumes, if it is still paused. If it is still playing, nothing happens. If it has stopped, the card plays from the start |
| The tag is replaced by another linked tag | The new card plays (or resumes, if it is the same card) |
| The tag is replaced by an unknown tag | Same as taking it off |

ferrisound remembers, for each reader, which tag and card it started last.
Only that tag pauses the player when it is taken off: music started from the
Lyrion app is never touched. This is kept in memory only, so after a server
restart the next tag plays its card from the start.

Lyrion is called in the background, one command after another. A reader gets
its answer right away, also when Lyrion is slow or offline. Failures are only
logged.

## Behaviour worth knowing

- An unknown tag never plays or pauses anything.
- Resuming only checks that the player is paused. If someone played and paused
  something else on it in between, putting the tag back resumes that.
- There is no setup mode. If you put a linked tag on a reader to relink it, it
  plays its current card as usual.
- Managing cards keeps working while Lyrion is offline. Only the picker and
  playing need Lyrion.

## Later

- Album and artist pickers.
- Proxying Lyrion artwork through ferrisound, because the Lyrion host may not be
  reachable from the browser. Albums need this, playlists don't.
- A setup mode per reader that suppresses playback, if relinking turns out to
  be annoying.
