## List (cards/index.html)

cards-title = Cards
card-new = New card
cards-empty = No cards yet.
cards-empty-hint = A card says what to play. Link tags to it, and putting one on a reader plays it.
# $tags: number of tags linked to the card
card-tag-count = { $tags ->
    [one] 1 tag
   *[other] { $tags } tags
}

## Unknown tags (cards/_unknown_tags.html)

unknown-tags = Unknown tags
# $reader: name of the reader
unknown-tag-on-reader = Unknown tag <span class="font-mono">{ $uid }</span> on <strong>{ $reader }</strong>
unknown-tag-link = Link to existing card

## Choosing a card for a tag (cards/link.html)

link-tag-title = Link tag { $uid }
link-tag-heading = Link tag <span class="font-mono">{ $uid }</span>
link-tag-intro = Choose the card it should play.
link-tag-empty = There are no cards yet.
link-tag-here = Link here
# $card: title of the card
link-tag-here-named = Link here: { $card }
link-tag-new-card = Create a new card instead

## Choosing a playlist (cards/picker.html)

picker-new-card = New card: choose a playlist
picker-change = Change playlist
# $url: the page itself
picker-unavailable = The Lyrion server can't be reached, so no playlists can be listed. Check that it's running, then <a class="link" href="{ $url }">try again</a>.
# $url: the page itself
picker-empty = Lyrion has no saved playlists yet. Save one in Lyrion, then <a class="link" href="{ $url }">reload this page</a>.
picker-filter = Filter playlists
picker-playlists = Playlists
picker-no-match = No playlist matches.

## Card form (cards/_details.html, cards/new.html, cards/edit.html)

card-details = Card details
card-title = Title
card-title-required = Enter a title for the card.
card-title-too-long = The title is too long.
card-subtitle = Subtitle
card-image-url = Image URL
card-image-hint = ferrisound keeps its own copy of the image. Without one, the card shows a placeholder.
card-image-url-invalid = The image URL must start with http:// or https://.
card-image-missing = The image couldn't be fetched, so the card shows a placeholder. Check the image URL, or save again to retry.
card-playback-required = Choose what the card plays.
card-uid-invalid = The tag's UID is invalid.
card-tag-to-link = Tag <span class="font-mono">{ $uid }</span> will be linked to this card.
card-delete = Delete card
# $tags: number of tags linked to the card
card-delete-confirm = { $tags ->
    [0] Delete this card?
    [one] Delete this card? 1 linked tag will be unlinked.
   *[other] Delete this card? { $tags } linked tags will be unlinked.
}

## Tags of a card (cards/_tags.html)

tags-title = Tags
tags-empty = No tags linked yet.
tags-linked = Linked tags
# $reader: name of the reader the tag is on
tag-on-reader = on { $reader }
tag-unlink = Unlink
tag-unlink-named = Unlink tag { $uid }
tags-on-readers-title = On readers now
tags-on-readers-empty = Put a tag on a reader to link it.
tags-on-readers = Tags on readers
# $url and $card: address and title of the card the tag is linked to
tag-belongs-to = belongs to <a class="link" href="{ $url }"><em>{ $card }</em></a>
# $card: title of the card the tag is linked to
tag-move-confirm = Move tag { $uid } from { $card } to this card?
tag-move = Move here
tag-link = Link

## What just happened (cards/_notice.html)

notice-dismiss = Dismiss
notice-created = Card created.
notice-created-linked = Card created. Tag { $uid } is linked to it.
notice-saved = Changes saved.
# $card: new title of the card
notice-playlist-changed = Playlist changed. The card now plays { $card }, and took its title.
notice-linked = Tag linked to this card.
notice-deleted = Card deleted. Its tags are unknown now.
notice-tag-linked = Tag { $uid } linked.
notice-tag-already-linked = Tag { $uid } is already linked.
# $card: title of the card the tag was linked to before
notice-tag-moved = Tag { $uid } moved here from { $card }.
notice-tag-unlinked = Tag { $uid } unlinked. It is unknown now.
