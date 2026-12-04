# syntax=docker/dockerfile:1
#
# One image recipe for the three Rust services. Build context: services/.
#
#   docker build --build-arg BIN=api      services/
#   docker build --build-arg BIN=worker   services/
#   docker build --build-arg BIN=importer services/
#
# The result is a distroless image (no shell, no package manager) holding one binary at
# /app/<bin>, owned by root and read-only for everyone else, so it runs as any uid on a
# read-only root filesystem (docs/SERVICE_CONTRACTS.md §5). Base images are pinned by
# version and digest.

ARG BIN=api

# ---------------------------------------------------------------------------------------
# Build: cargo-chef caches the dependency layer, so editing our code does not rebuild
# the ~300 crates underneath it.
FROM lukemathwalker/cargo-chef:0.1.78-rust-1.100.1-slim-trixie@sha256:20234e32ce2d4906ec279451b832300355b20557344506d0c638086b63a83ebb AS chef
WORKDIR /build
# The image ships the exact compiler that rust-toolchain.toml pins. Naming it here stops
# rustup from downloading the rustfmt/clippy components that file lists for developers.
# Queries are checked against the committed .sqlx cache: no database at build time.
ENV RUSTUP_TOOLCHAIN=1.100.1 \
    SQLX_OFFLINE=true \
    CARGO_TERM_COLOR=never

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
ARG BIN
COPY --from=planner /build/recipe.json recipe.json
RUN cargo chef cook --release --locked --bin "${BIN}" --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --bin "${BIN}" \
 && install -D -m 0555 "target/release/${BIN}" "/out/${BIN}"

# ---------------------------------------------------------------------------------------
# Runtime: glibc and CA certificates only.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2 AS runtime
ARG BIN
LABEL org.opencontainers.image.source="https://github.com/Plouplou37/PortFriendLio" \
      org.opencontainers.image.title="portfriendlio-${BIN}"
COPY --from=builder --chmod=0555 "/out/${BIN}" "/app/${BIN}"
# Compose forces 10001:10001 anyway; this makes a plain `docker run` match it.
USER 10001:10001

# ENTRYPOINT and HEALTHCHECK cannot expand build arguments, hence one stage per binary.
# BuildKit only builds the stage selected at the end.
FROM runtime AS runtime-api
EXPOSE 8080
ENTRYPOINT ["/app/api"]
HEALTHCHECK --interval=10s --timeout=3s --start-period=60s --retries=3 \
    CMD ["/app/api", "healthcheck"]

FROM runtime AS runtime-worker
EXPOSE 8081
ENTRYPOINT ["/app/worker"]
HEALTHCHECK --interval=10s --timeout=3s --start-period=30s --retries=3 \
    CMD ["/app/worker", "healthcheck"]

FROM runtime AS runtime-importer
EXPOSE 8090
ENTRYPOINT ["/app/importer"]
HEALTHCHECK --interval=10s --timeout=3s --start-period=10s --retries=3 \
    CMD ["/app/importer", "healthcheck"]

FROM runtime-${BIN}
