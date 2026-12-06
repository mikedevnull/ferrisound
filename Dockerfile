# syntax=docker/dockerfile:1

# ---- frontend assets ---------------------------------------------------------
FROM node:24-slim AS assets
WORKDIR /src

COPY package.json package-lock.json ./
RUN --mount=type=cache,target=/root/.npm npm ci --no-audit --no-fund
COPY assets ./assets
COPY templates ./templates
RUN npm run build

# ---- builder -----------------------------------------------------------------
FROM rust:1-slim-trixie AS builder
WORKDIR /src

# playwright-rs is a dev-dependency only, but skip its driver download just in case.
ENV PLAYWRIGHT_SKIP_DRIVER_DOWNLOAD=1

COPY . .
COPY --from=assets /src/static ./static
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/usr/local/cargo/git,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked --bin ferrisound \
    && cp target/release/ferrisound /usr/local/bin/ferrisound

# ---- runtime -----------------------------------------------------------------
FROM debian:trixie-slim AS runtime

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin ferrisound \
    && mkdir -p /data && chown ferrisound:ferrisound /data

COPY --from=builder /usr/local/bin/ferrisound /usr/local/bin/ferrisound

USER ferrisound
WORKDIR /data
VOLUME ["/data"]

ENV FERRISOUND__SERVER__HOST=0.0.0.0 \
    FERRISOUND__SERVER__PORT=8080 \
    FERRISOUND__DATABASE__URL=sqlite:///data/ferrisound.db?mode=rwc \
    FERRISOUND__LOG__FORMAT=json

EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/ferrisound"]
