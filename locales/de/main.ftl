## Layout (base.html)

tagline = Tag auflegen. Musik hören.
nav-readers = Lesegeräte
nav-cards = Karten
nav-language = Sprache

## Card form (cards/_details.html)

card-details = Kartendetails
card-title = Titel
card-title-hint = Gib einen Titel für die Karte ein.
card-subtitle = Untertitel
card-image-url = Bild-URL
optional = (optional)
card-image-hint = ferrisound speichert eine eigene Kopie des Bildes. Ohne Bild zeigt die Karte einen Platzhalter.

# $tags: number of tags linked to the card
card-delete-confirm = { $tags ->
    [0] Diese Karte löschen?
    [one] Diese Karte löschen? 1 verknüpfter Tag wird gelöst.
   *[other] Diese Karte löschen? { $tags } verknüpfte Tags werden gelöst.
}
