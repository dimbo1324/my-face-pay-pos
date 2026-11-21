# syntax=docker/dockerfile:1.12
#
# One image definition for every Rust service; the service is chosen with
# `--build-arg SERVICE=<crate name>`. Build from the repository root:
#   docker build -f deploy/docker/rust-service.Dockerfile --build-arg SERVICE=gateway .
#
# PROFILE=debug and FEATURES=<list> exist for the owner's demo stand only
# (docker-compose.stand.yml): the payment adapter's `simulator` feature compiles in debug
# builds only. Release images keep the defaults.

ARG RUST_VERSION=1.99.1

FROM rust:${RUST_VERSION}-slim-trixie AS builder

ARG SERVICE
ARG RUST_VERSION
ARG PROFILE=release
ARG FEATURES=

# The image already ships the pinned toolchain; this stops rustup from downloading the
# developer components listed in rust-toolchain.toml.
ENV RUSTUP_TOOLCHAIN=${RUST_VERSION}

RUN apt-get update \
    && apt-get install --yes --no-install-recommends protobuf-compiler libprotobuf-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src

COPY . .

# `sharing=locked`: compose builds the services in parallel, and two cargo runs unpacking into
# one shared registry cache fail with "File exists".
RUN --mount=type=cache,target=/usr/local/cargo/registry,sharing=locked \
    --mount=type=cache,target=/src/target,sharing=locked \
    test -n "${SERVICE}" \
    && case "${PROFILE}" in \
         release) profile_flag=--release; target_dir=release ;; \
         debug) profile_flag=; target_dir=debug ;; \
         *) echo "PROFILE must be release or debug" >&2; exit 1 ;; \
       esac \
    && cargo build ${profile_flag} --locked --package "${SERVICE}" \
         ${FEATURES:+--features "${FEATURES}"} \
    && install -D "target/${target_dir}/${SERVICE}" /out/service \
    && mkdir -p /out/logs

# Distroless publishes no version tags; the digest pins the multi-arch index of `nonroot`.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:cb87acc574abe719b6e5c547384defa2f7b1f24af9605d3f618cf852495d8be2 AS runtime

ARG SERVICE

LABEL org.opencontainers.image.title="facepay-${SERVICE}" \
      org.opencontainers.image.source="https://github.com/dimbo1324/my-face-pay-pos" \
      org.opencontainers.image.licenses="LicenseRef-Proprietary"

COPY --from=builder /out/service /usr/local/bin/service
COPY --from=builder --chown=65532:65532 /out/logs /var/log/facepay

ENV FACEPAY_LOG__DIRECTORY=/var/log/facepay \
    FACEPAY_LOG__CONSOLE_FORMAT=json \
    FACEPAY_HEALTH__BIND_ADDRESS=0.0.0.0:8080

EXPOSE 8080

USER nonroot

ENTRYPOINT ["/usr/local/bin/service"]
