# actix-web-livereload

[actix-web](https://actix.rs) middleware that reloads open browser pages when
the server restarts — for a quick edit → recompile → see-it loop with
`cargo watch`, `watchexec` & co.

- Works with any template engine: it adds one `<script>` tag to HTML responses.
- No extra route to register; the middleware serves its own endpoints.
- No inline script, so a `script-src 'self'` Content Security Policy is fine.
- Plays well with htmx and Turbo: partials are untouched and swapped-in pages
  don't start a second watcher.

## Usage

```rust
use actix_web::{App, HttpServer, middleware::Condition};
use actix_web_livereload::LiveReload;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Create it once, outside the factory closure: all workers must share
    // the same boot id.
    let livereload = LiveReload::new();

    HttpServer::new(move || {
        App::new()
            // Only in debug builds.
            .wrap(Condition::new(cfg!(debug_assertions), livereload.clone()))
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}
```

Then run the server under a watcher, e.g. `watchexec --restart -- cargo run`.

## How it works

Each `LiveReload::new()` gets a *boot id* unique to the server process. HTML
pages get

```html
<script src="/_livereload/client.js" data-boot-id="…" …></script>
```

inserted before `</body>`. The client polls `/_livereload/boot-id`:

| Server answers       | Client                                     |
| -------------------- | ------------------------------------------ |
| same boot id         | nothing (hides the overlay if it is shown) |
| different boot id    | reloads the page                           |
| non-2xx (e.g. 404)   | reloads the page                           |
| nothing (down)       | shows a "server unavailable" overlay       |

Only `text/html` responses with a complete (non-streamed), unencoded body and
a `</body>` tag are modified. If you use `Compress`, register this middleware
before it (so it wraps closer to your handlers and sees the plain body).

## Options

```rust
# use std::time::Duration;
# use actix_web_livereload::LiveReload;
LiveReload::new()
    .prefix("/_dev/reload")                    // default: /_livereload
    .poll_interval(Duration::from_millis(500)) // default: 1s
    .overlay(false);                           // default: true
```

To draw your own UI, disable the overlay and listen for the
`livereload:disconnected`, `livereload:connected` and `livereload:reload`
events on `document`.

## License

AGPL-3.0-or-later
