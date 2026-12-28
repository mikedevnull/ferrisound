## List (reader/index.html)

readers-title = Readers
reader-add = Add reader
readers-empty = No readers registered yet.
readers-empty-hint = <a href="/readers/new">Go ahead and add one now</a>.

## Status (reader/_reader.html)

reader-no-tag = tag
reader-configure = Configure
# $reader: name of the reader
reader-configure-named = Configure reader { $reader }
reader-offline = Offline
# $ago: one of the `ago-` messages below
reader-last-seen = Last seen { $ago }
reader-not-connected = Not connected
reader-idle = Idle
reader-waiting = Waiting for a tag…
reader-tag-uid = UID { $uid }

ago-now = just now
ago-minutes = { $minutes } min ago
ago-hours = { $hours } h ago
ago-days = { $days ->
    [one] 1 day ago
   *[other] { $days } days ago
}

## Form for adding and configuring (reader/new.html, reader/configure.html)

# $reader: name of the reader
reader-configure-title = Configure { $reader }
reader-add-intro = Name the card reader and choose the Lyrion player it should start music on.
reader-details = Reader details
reader-name = Name
reader-name-placeholder = e.g. Kids room
reader-name-required = Enter a name for the reader.
reader-name-too-long = The name is too long.
reader-player = Player
reader-player-choose = Choose a player
reader-player-required = Choose the player this reader controls.
reader-player-hint = Scanning a tag on this reader starts playback here.
# $player: name of the player
reader-player-offline = { $player } (offline)
# $player: id of the player
reader-player-unknown = { $player } (not known to Lyrion)
reader-players-unavailable = The Lyrion server can't be reached, so no players can be listed. Check that it's running, then reload this page.
reader-players-empty = Lyrion doesn't know any players yet. Switch one on, then reload this page.
reader-player-locked = The Lyrion server can't be reached, so the player can't be changed right now. You can still rename the reader.

## Deleting (reader/configure.html)

reader-delete = Delete reader
# $reader: name of the reader
reader-delete-title = Delete { $reader }?
reader-delete-text = Its token stops working, so the device can't connect anymore. To use it again, you'll have to add it as a new reader.
reader-delete-submit = Delete
dialog-close = Close

## Token (reader/created.html)

reader-added = Reader added
# $reader: name of the reader
reader-added-text = <strong class="break-words">{ $reader }</strong> is registered. Enter this token in the reader's configuration so it can connect.
token-once = Copy the token now. This is the only time it's shown, and it can't be retrieved later.
token = Token
token-copy = Copy
token-copied = Token copied.
token-copy-failed = Couldn't copy automatically. The token is selected, so copy it manually.
done = Done
