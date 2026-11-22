# syntax=docker/dockerfile:1.12
#
# Backup and restore tools (compose profile `backup`): pg_dump/pg_restore of the same
# PostgreSQL release as the server, age for public-key encryption, curl and jq for the Qdrant
# snapshot API. No credential, key or data is part of the image. Build from the repository
# root:
#   docker build -f deploy/docker/backup.Dockerfile deploy/backup

ARG POSTGRES_IMAGE=postgres:18.6-alpine

FROM ${POSTGRES_IMAGE} AS check

# The three commands are thin entry points; their work is in the sourced scripts of lib/.
COPY lib/ /scripts/lib/
COPY facepay-backup facepay-restore facepay-backup-loop /scripts/

RUN for script in /scripts/facepay-* /scripts/lib/*.sh; do sh -n "${script}" || exit 1; done

FROM ${POSTGRES_IMAGE} AS runtime

LABEL org.opencontainers.image.title="facepay-backup" \
      org.opencontainers.image.source="https://github.com/dimbo1324/my-face-pay-pos" \
      org.opencontainers.image.licenses="LicenseRef-Proprietary"

RUN apk add --no-cache age=1.3.2-r1 curl=8.23.0-r0 jq=1.8.2-r0 \
    && addgroup -S -g 65532 facepay \
    && adduser -S -D -H -u 65532 -G facepay -s /sbin/nologin facepay \
    && install -d -o 65532 -g 65532 -m 0700 /work /backups \
    && install -d -o 65532 -g 65532 -m 0755 /var/log/facepay

COPY --from=check /scripts/lib/ /usr/local/lib/facepay/
COPY --from=check --chmod=0755 /scripts/facepay-backup /scripts/facepay-restore /scripts/facepay-backup-loop /usr/local/bin/

ENV FACEPAY_BACKUP_DIR=/backups \
    FACEPAY_BACKUP_WORK_DIR=/work \
    FACEPAY_BACKUP_LOG_FILE=/var/log/facepay/backup.jsonl

USER 65532:65532

WORKDIR /work

ENTRYPOINT []

CMD ["facepay-backup"]
