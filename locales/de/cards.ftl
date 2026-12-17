## List (cards/index.html)

cards-title = Karten
card-new = Neue Karte
cards-empty = Noch keine Karten.
cards-empty-hint = Eine Karte legt fest, was abgespielt wird. Verknüpfe Tags mit ihr: Sobald einer davon auf einem Lesegerät liegt, wird sie abgespielt.
# $tags: number of tags linked to the card
card-tag-count = { $tags ->
    [one] 1 Tag
   *[other] { $tags } Tags
}

## Unknown tags (cards/_unknown_tags.html)

unknown-tags = Unbekannte Tags
# $reader: name of the reader
unknown-tag-on-reader = Unbekannter Tag <span class="font-mono">{ $uid }</span> auf <strong>{ $reader }</strong>
unknown-tag-link = Mit vorhandener Karte verknüpfen

## Choosing a card for a tag (cards/link.html)

link-tag-title = Tag { $uid } verknüpfen
link-tag-heading = Tag <span class="font-mono">{ $uid }</span> verknüpfen
link-tag-intro = Wähle die Karte, die er abspielen soll.
link-tag-empty = Es gibt noch keine Karten.
link-tag-here = Verknüpfen
# $card: title of the card
link-tag-here-named = Verknüpfen mit: { $card }
link-tag-new-card = Stattdessen neue Karte erstellen

## Choosing a playlist (cards/picker.html)

picker-new-card = Neue Karte: Playlist auswählen
picker-change = Playlist ändern
# $url: the page itself
picker-unavailable = Der Lyrion-Server ist nicht erreichbar, deshalb können keine Playlists angezeigt werden. Prüfe, ob er läuft, und <a class="link" href="{ $url }">versuche es noch einmal</a>.
# $url: the page itself
picker-empty = Lyrion hat noch keine gespeicherten Playlists. Speichere eine in Lyrion und <a class="link" href="{ $url }">lade diese Seite neu</a>.
picker-filter = Playlists filtern
picker-playlists = Playlists
picker-no-match = Keine passende Playlist.

## Card form (cards/_details.html, cards/new.html, cards/edit.html)

card-details = Kartendetails
card-title = Titel
card-title-required = Gib einen Titel für die Karte ein.
card-title-too-long = Der Titel ist zu lang.
card-subtitle = Untertitel
card-image-url = Bild-URL
card-image-hint = ferrisound speichert eine eigene Kopie des Bildes. Ohne Bild zeigt die Karte einen Platzhalter.
card-image-url-invalid = Die Bild-URL muss mit http:// oder https:// beginnen.
card-image-missing = Das Bild konnte nicht geladen werden, deshalb zeigt die Karte einen Platzhalter. Prüfe die Bild-URL oder speichere noch einmal, um es erneut zu versuchen.
card-playback-required = Wähle aus, was die Karte abspielt.
card-uid-invalid = Die UID des Tags ist ungültig.
card-tag-to-link = Tag <span class="font-mono">{ $uid }</span> wird mit dieser Karte verknüpft.
card-delete = Karte löschen
# $tags: number of tags linked to the card
card-delete-confirm = { $tags ->
    [0] Diese Karte löschen?
    [one] Diese Karte löschen? Die Verknüpfung mit 1 Tag wird aufgehoben.
   *[other] Diese Karte löschen? Die Verknüpfung mit { $tags } Tags wird aufgehoben.
}

## Tags of a card (cards/_tags.html)

tags-title = Tags
tags-empty = Noch keine Tags verknüpft.
tags-linked = Verknüpfte Tags
# $reader: name of the reader the tag is on
tag-on-reader = auf { $reader }
tag-unlink = Trennen
tag-unlink-named = Tag { $uid } trennen
tags-on-readers-title = Gerade auf Lesegeräten
tags-on-readers-empty = Lege einen Tag auf ein Lesegerät, um ihn zu verknüpfen.
tags-on-readers = Tags auf Lesegeräten
# $url and $card: address and title of the card the tag is linked to
tag-belongs-to = gehört zu <a class="link" href="{ $url }"><em>{ $card }</em></a>
# $card: title of the card the tag is linked to
tag-move-confirm = Tag { $uid } von { $card } zu dieser Karte verschieben?
tag-move = Hierher verschieben
tag-link = Verknüpfen

## What just happened (cards/_notice.html)

notice-dismiss = Ausblenden
notice-created = Karte erstellt.
notice-created-linked = Karte erstellt. Tag { $uid } ist mit ihr verknüpft.
notice-saved = Änderungen gespeichert.
# $card: new title of the card
notice-playlist-changed = Playlist geändert. Die Karte spielt jetzt { $card } ab und hat den Titel übernommen.
notice-linked = Tag mit dieser Karte verknüpft.
notice-deleted = Karte gelöscht. Ihre Tags sind jetzt unbekannt.
notice-tag-linked = Tag { $uid } verknüpft.
notice-tag-already-linked = Tag { $uid } ist schon verknüpft.
# $card: title of the card the tag was linked to before
notice-tag-moved = Tag { $uid } von { $card } hierher verschoben.
notice-tag-unlinked = Tag { $uid } getrennt. Er ist jetzt unbekannt.
