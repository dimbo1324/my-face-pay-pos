# syntax=docker/dockerfile:1.12
#
# The demo stand's tool box: `cargo xtask` built inside the pinned Rust image, so the stand's
# host needs Docker and nothing else. deploy/stand/facepay-stand runs it with the repository
# mounted at /src, where xtask expects its workspace:
#   docker build -f deploy/docker/stand-tools.Dockerfile -t facepay/stand-tools:local .
#   docker run --rm -v "$PWD:/src" facepay/stand-tools:local stand env

ARG RUST_VERSION=1.99.1

FROM rust:${RUST_VERSION}-slim-trixie

ARG RUST_VERSION

ENV RUSTUP_TOOLCHAIN=${RUST_VERSION}

WORKDIR /src

COPY . .

RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    cargo build --release --locked --package xtask \
    && install -D target/release/xtask /usr/local/bin/xtask

ENTRYPOINT ["/usr/local/bin/xtask"]
