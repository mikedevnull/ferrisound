# ferrisound task runner — run `just` to list recipes.

set dotenv-load

db_url := env("FERRISOUND__DATABASE__URL", "sqlite://ferrisound.db?mode=rwc")
image := "ferrisound:dev"

# List available recipes
default:
    @just --list --unsorted

# ---- setup -------------------------------------------------------------------

# Install dev tools and the Playwright browser
setup:
    cargo install --locked watchexec-cli
    cargo install --locked sqlx-cli --no-default-features --features sqlite,rustls
    just assets
    cargo run --example install-browsers -- chromium
    @[ -f .env ] || cp .env.example .env
    just db-migrate

# ---- frontend ----------------------------------------------------------------

# Install npm dependencies and build static/ (Tailwind/daisyUI CSS, htmx)
assets:
    npm ci --no-audit --no-fund
    npm run build

# ---- run ---------------------------------------------------------------------

# Run the server once
run *args:
    cargo run -- {{ args }}

# Dev server: Tailwind in watch mode + rebuild/restart on changes to code, templates, CSS, migrations
dev:
    #!/bin/sh
    set -e
    [ -d node_modules ] || npm ci --no-audit --no-fund
    npm run --silent build
    # Tailwind rebuilds static/app.css when templates or assets/ change; that restarts the server below.
    npm run --silent watch:css &
    trap 'kill $! 2>/dev/null' EXIT INT TERM
    # Optional local config files are only watched if present. They're gitignored,
    # hence --no-vcs-ignore (safe: only the explicit paths below are watched).
    extra=""
    for f in ferrisound.toml .env; do [ -f "$f" ] && extra="$extra --watch $f"; done
    watchexec --restart --clear --stop-timeout 5s --no-vcs-ignore \
        --watch src --watch templates --watch locales --watch static --watch migrations \
        --watch crates --watch Cargo.toml $extra \
        -- cargo run

# Simulated tag reader REPL (token from --token or FERRISOUND_READER_TOKEN)
reader *args:
    cargo run --example reader-sim -- {{ args }}

# ---- quality -----------------------------------------------------------------

# Format all code
fmt:
    cargo fmt --all

# Lint with clippy (same flags as CI)
lint:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Unit and HTTP integration tests
test *args:
    cargo test --workspace {{ args }}

# Browser end-to-end tests (Playwright)
e2e *args:
    cargo test --features e2e --test e2e {{ args }}

# Rerun tests on every change
test-watch:
    watchexec --clear --watch src --watch templates --watch locales --watch tests --watch migrations --watch crates -- cargo test --workspace

# Everything CI checks: format, lint, sqlx cache, tests, e2e
ci: assets
    cargo fmt --all --check
    just lint
    just db-prepare-check
    just test
    just e2e

# ---- database ----------------------------------------------------------------

# Apply pending migrations (the app also does this on startup)
db-migrate:
    sqlx database create --database-url '{{ db_url }}'
    sqlx migrate run --database-url '{{ db_url }}'

# Revert the latest migration (only works for reversible migrations)
db-revert:
    sqlx migrate revert --database-url '{{ db_url }}'

# Show migration status
db-status:
    sqlx migrate info --database-url '{{ db_url }}'

# Create a new migration: just db-new add_players
db-new name:
    sqlx migrate add {{ name }}

# Drop and recreate the local database
db-reset:
    sqlx database drop -y --database-url '{{ db_url }}'
    just db-migrate

# Refresh the .sqlx/ query cache (used to build without a database, e.g. CI/Docker). Run after changing queries or migrations.
db-prepare: db-migrate
    DATABASE_URL='{{ db_url }}' cargo sqlx prepare --workspace -- --all-targets --all-features

# Fail if the .sqlx/ query cache is out of date
db-prepare-check: db-migrate
    DATABASE_URL='{{ db_url }}' cargo sqlx prepare --workspace --check -- --all-targets --all-features

# Open a sqlite shell on the local database
db-shell:
    sqlite3 "$(echo '{{ db_url }}' | sed -E 's#^sqlite://##; s#\?.*$##')"

# ---- docker ------------------------------------------------------------------

# Build the Docker image
docker-build:
    docker build -t {{ image }} .

# Run the Docker image on :8080 with a persistent volume
docker-run: docker-build
    docker run --rm -it -p 8080:8080 -v ferrisound-data:/data {{ image }}
