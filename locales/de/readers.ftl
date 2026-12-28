## List (reader/index.html)

readers-title = Lesegeräte
reader-add = Lesegerät hinzufügen
readers-empty = Noch keine Lesegeräte eingerichtet.
readers-empty-hint = <a href="/readers/new">Füge jetzt eins hinzu</a>.

## Status (reader/_reader.html)

reader-no-tag = Tag
reader-configure = Einstellen
# $reader: name of the reader
reader-configure-named = Lesegerät { $reader } einstellen
reader-offline = Offline
# $ago: one of the `ago-` messages below
reader-last-seen = Zuletzt gesehen: { $ago }
reader-not-connected = Nicht verbunden
reader-idle = Bereit
reader-waiting = Wartet auf einen Tag…
reader-tag-uid = UID { $uid }

ago-now = gerade eben
ago-minutes = vor { $minutes } Min.
ago-hours = vor { $hours } Std.
ago-days = { $days ->
    [one] vor 1 Tag
   *[other] vor { $days } Tagen
}

## Form for adding and configuring (reader/new.html, reader/configure.html)

# $reader: name of the reader
reader-configure-title = { $reader } einstellen
reader-add-intro = Gib dem Lesegerät einen Namen und wähle den Lyrion-Player, auf dem es Musik starten soll.
reader-details = Angaben zum Lesegerät
reader-name = Name
reader-name-placeholder = z. B. Kinderzimmer
reader-name-required = Gib einen Namen für das Lesegerät ein.
reader-name-too-long = Der Name ist zu lang.
reader-player = Player
reader-player-choose = Player auswählen
reader-player-required = Wähle den Player, den dieses Lesegerät steuert.
reader-player-hint = Ein Tag auf diesem Lesegerät startet die Wiedergabe hier.
# $player: name of the player
reader-player-offline = { $player } (offline)
# $player: id of the player
reader-player-unknown = { $player } (Lyrion nicht bekannt)
reader-players-unavailable = Der Lyrion-Server ist nicht erreichbar, deshalb können keine Player angezeigt werden. Prüfe, ob er läuft, und lade diese Seite dann neu.
reader-players-empty = Lyrion kennt noch keine Player. Schalte einen ein und lade diese Seite dann neu.
reader-player-locked = Der Lyrion-Server ist nicht erreichbar, deshalb kann der Player gerade nicht geändert werden. Umbenennen kannst du das Lesegerät trotzdem.

## Deleting (reader/configure.html)

reader-delete = Lesegerät löschen
# $reader: name of the reader
reader-delete-title = { $reader } löschen?
reader-delete-text = Der Token wird ungültig, das Gerät kann sich dann nicht mehr verbinden. Um es wieder zu verwenden, musst du es als neues Lesegerät hinzufügen.
reader-delete-submit = Löschen
dialog-close = Schließen

## Token (reader/created.html)

reader-added = Lesegerät hinzugefügt
# $reader: name of the reader
reader-added-text = <strong class="break-words">{ $reader }</strong> ist eingerichtet. Trage diesen Token in der Konfiguration des Lesegeräts ein, damit es sich verbinden kann.
token-once = Kopiere den Token jetzt. Er wird nur dieses eine Mal angezeigt und lässt sich später nicht mehr abrufen.
token = Token
token-copy = Kopieren
token-copied = Token kopiert.
token-copy-failed = Automatisches Kopieren hat nicht geklappt. Der Token ist markiert, kopiere ihn von Hand.
done = Fertig
