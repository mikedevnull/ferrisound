## Layout (base.html)

tagline = Tap a tag. Hear your music.
nav-readers = Readers
nav-cards = Cards
nav-language = Language

## Card form (cards/_details.html)

card-details = Card details
card-title = Title
card-title-hint = Enter a title for the card.
card-subtitle = Subtitle
card-image-url = Image URL
optional = (optional)
card-image-hint = ferrisound keeps its own copy of the image. Without one, the card shows a placeholder.

# $tags: number of tags linked to the card
card-delete-confirm = { $tags ->
    [0] Delete this card?
    [one] Delete this card? 1 linked tag will be unlinked.
   *[other] Delete this card? { $tags } linked tags will be unlinked.
}
