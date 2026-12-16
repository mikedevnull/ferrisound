# Reader protocol

How a tag reader talks to the ferrisound server. Read this if you want to build
a reader, for example with an ESP32 and an RFID module.

> **Status:** Implemented. Putting a linked tag on a reader plays its card,
> taking it off pauses.

## Overview

A reader tells the server which tag is on it right now. It does so with a single
HTTP request, sent whenever the tag changes and every 30 seconds in between. The
repeated request also shows the server that the reader is still alive.

There are no separate "inserted" or "removed" messages. The server works those
out by comparing each report with the previous one, so a lost request is
corrected by the next one.

The reader doesn't need to know what a tag plays, or on which player. That is
configured on the server.

## Setup

A reader needs two settings:

| Setting | Example | Where it comes from |
|---|---|---|
| Server URL | `http://ferrisound.local:8080` | Your ferrisound installation |
| Token | `fs_...` (46 characters) | Shown once when you add the reader in the web interface |

The token identifies the reader, so each reader needs its own. Keep both settings
configurable.

## Checking the settings

Check both settings after setup and on every boot, before the first report, and
tell the user what is wrong. This takes two requests.

**1. Is this a ferrisound server?** `GET /api/info` needs no token:

```http
GET /api/info HTTP/1.1
Host: ferrisound.local:8080
```

```json
{ "service": "ferrisound", "version": "0.2.0", "api": [1] }
```

| Field | Description |
|---|---|
| `service` | Always `"ferrisound"`. Match on this field |
| `version` | Server version, for display only. Don't parse it |
| `api` | Supported reader-API major versions, as integers. This protocol is version `1` |

`/api/info` has no version in its path and stays where it is when new API
versions arrive.

**2. Is the token valid?** `GET /api/v1/reader/me` with the token:

```http
GET /api/v1/reader/me HTTP/1.1
Host: ferrisound.local:8080
Authorization: Bearer fs_...
```

```json
{ "id": "6f1c…", "label": "Living room" }
```

The label is the reader's name in the web interface. Show it in setup pages
and logs, for example "Connected as *Living room*". Ignore fields you don't
know. This request is not a report: it doesn't make the reader show as online
and doesn't count as its first state.

**Results:**

| Reader sees | Meaning |
|---|---|
| No connection / timeout | Server not reachable |
| `GET /api/info` → 404, not JSON, or `service` isn't `ferrisound` | Wrong URL, or not a ferrisound server |
| `/api/info` doesn't list API `1` | Server version incompatible |
| `GET /api/v1/reader/me` → `401` | Token missing or invalid |
| `GET /api/v1/reader/me` → `403` | Token known, but the reader isn't allowed. Show it separately from `401` |
| `GET /api/v1/reader/me` → `200` | All good, and the reader learns its label |

ferrisound before 0.2 answers `404` on `/api/info`, so show "not a ferrisound
server, or ferrisound older than 0.2" in that case. The server currently never
answers `403`; it is reserved for later, for example for disabled readers.

Keep retrying a server that isn't reachable, with the same [backoff as
reports](#retries): the reader may start before the server, for example after
a power cut. Only treat "wrong server", "incompatible" and "token rejected" as
setup errors.

By hand with curl:

```sh
curl -i http://localhost:8080/api/info
curl -i http://localhost:8080/api/v1/reader/me -H "Authorization: Bearer $TOKEN"
```

## Reporting the state

```http
PUT /api/v1/reader/state HTTP/1.1
Host: ferrisound.local:8080
Authorization: Bearer fs_...
Content-Type: application/json

{"tag": "04E19C77"}
```

| Field | Type | Description |
|---|---|---|
| `tag` | string or `null`, required | UID of the tag on the reader, or `null` if there is none |

The UID is written as hexadecimal bytes in the order the RFID module returns
them, two digits per byte, for example `04E19C77`. The server ignores case and
accepts `:` between bytes, so `04:e1:9c:77` is the same tag. A UID has 1 to 16
bytes. Keep leading zeros.

The server ignores fields it doesn't know. Send `Content-Type: application/json`,
but the server also accepts the request without it. The body may be at most
1024 bytes.

### Responses

| Status | Meaning | What the reader does |
|---|---|---|
| Any `2xx` | State accepted | Nothing. Reports again after 30 seconds or on the next change |
| `401 Unauthorized` | Token missing or not valid, for example because the reader was deleted | Signals an error. Tries again after 30 seconds or on the next change |
| `403 Forbidden` | Token known, but the reader isn't allowed. Not used yet | Signals an error. Tries again after 30 seconds or on the next change |
| Any other `4xx` | The request is wrong, usually a bug in the reader | Signals an error. Tries again after 30 seconds or on the next change |
| `5xx`, timeout or no connection | Temporary problem | [Retries](#retries) |

Treat every `2xx` status as success, not only `204`. The server currently answers
`204 No Content`, but may later answer `200 OK` with a JSON object. A reader that
reads the body must ignore fields it doesn't know.

Success only means that the server received the state. It is also the response
for tags the server doesn't know, and it doesn't tell whether music is playing.

Response bodies of errors are meant for humans. Don't parse them.

## Reader behaviour

### When to report

1. **After starting,** once the first scan is complete. Don't report `null` just
   because nothing has been scanned yet: the server would take it as a removal.
2. **When the tag changes,** immediately.
3. **Otherwise every 30 seconds,** counted from the last report.

The server shows a reader as offline when it hasn't heard from it for 90 seconds.

### Detecting tags

- **Debounce removals.** RFID modules often miss a tag that is still there. Only
  treat it as removed after several failed reads in a row.
- **Report one tag.** If there are several tags on the reader, keep reporting the
  same one until it is removed.

### Sending

- **One request at a time.** Wait for a response or a timeout before sending the
  next request, so that reports can't overtake each other. 5 seconds is a good
  timeout.
- **Always send the current state.** If the tag changes while a request is
  running, send the new state as soon as that request is finished. Don't queue
  older states, or music might start long after the tag was used.

### Retries

After a temporary problem, wait 1 second before trying again, then 2, 4, 8 and
16 seconds, then 30 seconds between all further attempts. Send the state as it is
at the time of the retry. If the tag changes while waiting, send it right away.
Start again at 1 second after any successful report.

## What the server does with a report

The server compares each report with the previous one from the same reader:

| Previous state | Report | Event |
|---|---|---|
| Unknown, the server has just started | Any | None, the state is only remembered |
| No tag | Tag A | A was inserted |
| Tag A | Tag A | None |
| Tag A | Tag B | A was replaced by B |
| Tag A | No tag | A was removed |
| No tag | No tag | None |

What happens on each event is up to the server and isn't part of this
protocol. Currently an inserted tag plays its card and a removed tag pauses it,
see [cards](cards.md#playing).

The server keeps this state in memory only. If it restarts while a tag is on the
reader, there is no event until the tag changes. A restart of the reader causes
no event, as long as it reports the same tag as before.

## Security

The token is sent unencrypted over plain HTTP, so anyone who can read the network
traffic can copy it. That is usually fine in a home network. Anywhere else, put
a reverse proxy with HTTPS in front of the server.

Treat the token like a password and don't write it to logs.

## Trying it without hardware

The reader simulator follows this protocol, including heartbeats and retries.
On startup it checks its settings and prints the result:

```sh
just reader --token fs_...   # or set FERRISOUND_READER_TOKEN in .env
reader> 1                    # insert preset tag 1 (F5000001)
reader> eject
reader> offline              # stop sending, the server marks it offline after 90 s
```

Or by hand with curl:

```sh
# Insert a tag
curl -i -X PUT http://localhost:8080/api/v1/reader/state \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"tag": "04E19C77"}'

# Remove it
curl -i -X PUT http://localhost:8080/api/v1/reader/state \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"tag": null}'
```

## Future extensions

The `v1` in the path changes only if existing readers would stop working. New
optional fields can be added at any time.

Other triggers such as buttons are not supported. A button press is a one-time
event rather than a state, so it would get its own endpoint next to `state`.
