# Hardened PostgreSQL 18.6 image with pgAudit 18.1 (PostgreSQL License) and pg_stat_statements.
# Multi-stage build keeps compilers and headers out of the runtime container.

FROM postgres:18.6-alpine AS builder

ARG PGAUDIT_VERSION=18.1

RUN apk add --no-cache \
        git \
        make \
        gcc \
        musl-dev \
        openssl-dev \
        krb5-dev \
        postgresql18-dev \
    && git clone --depth 1 --branch "${PGAUDIT_VERSION}" https://github.com/pgaudit/pgaudit.git /tmp/pgaudit \
    && make -C /tmp/pgaudit USE_PGXS=1 with_llvm=no \
    && make -C /tmp/pgaudit USE_PGXS=1 with_llvm=no install \
    && rm -rf /tmp/pgaudit

FROM postgres:18.6-alpine

COPY --from=builder /usr/local/lib/postgresql/pgaudit.so /usr/local/lib/postgresql/pgaudit.so
COPY --from=builder /usr/local/share/postgresql/extension/pgaudit* /usr/local/share/postgresql/extension/
