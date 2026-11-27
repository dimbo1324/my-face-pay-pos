# facepay-backup: one encrypted backup of PostgreSQL and Qdrant.
# Sourced by its entry script: the functions, then the main sequence.

configure_recipients() {
    if [ -n "${FACEPAY_BACKUP_AGE_RECIPIENTS_FILE:-}" ]; then
        [ -r "${FACEPAY_BACKUP_AGE_RECIPIENTS_FILE}" ] ||
            fail "FACEPAY_BACKUP_AGE_RECIPIENTS_FILE names an unreadable file"
        tr -d '\r' <"${FACEPAY_BACKUP_AGE_RECIPIENTS_FILE}" | grep -v '^[[:space:]]*#' |
            tr ', ' '\n\n' | sed '/^$/d' >"${WORK}/recipients"
    else
        printf '%s\n' "${FACEPAY_BACKUP_AGE_RECIPIENTS:-}" | tr ', ' '\n\n' |
            sed '/^$/d' >"${WORK}/recipients"
    fi

    if grep -qi 'AGE-SECRET-KEY' "${WORK}/recipients"; then
        fail "a PRIVATE age key was configured as a recipient: remove it from this host and rotate it"
    fi

    [ -s "${WORK}/recipients" ] ||
        fail "no age recipient configured: set FACEPAY_BACKUP_AGE_RECIPIENTS (public keys, age1...)"

    if grep -qv '^age1[0-9a-z]\{58\}$' "${WORK}/recipients"; then
        fail "every recipient must be an age X25519 public key (age1 followed by 58 characters)"
    fi

    log info "encrypting to $(wc -l <"${WORK}/recipients" | tr -d ' ') age recipient(s)"
}

encrypt() {
    age --encrypt --recipients-file "${WORK}/recipients" --output "$1"
}

backup_collection() {
    collection="$1"
    attempt=1

    check_name "${collection}"

    while :; do
        before=$(qdrant_count "${collection}")
        snapshot=$(qdrant POST "/collections/${collection}/snapshots?wait=true" | jq -r '.result.name')

        check_name "${snapshot}"
        qdrant GET "/collections/${collection}/snapshots/${snapshot}" |
            encrypt "${STAGING}/qdrant-${collection}.snapshot.age"
        qdrant DELETE "/collections/${collection}/snapshots/${snapshot}?wait=true" >/dev/null
        after=$(qdrant_count "${collection}")

        if [ "${before}" = "${after}" ]; then
            break
        fi

        [ "${attempt}" -lt 3 ] ||
            fail "collection ${collection} kept changing during three snapshots; retry later"
        log warn "collection ${collection} changed during the snapshot (${before} -> ${after}); retrying"
        attempt=$((attempt + 1))
    done

    jq -cn --arg name "${collection}" --argjson points "${after}" \
        --arg file "qdrant-${collection}.snapshot.age" \
        '{name: $name, points: $points, file: $file}' >>"${WORK}/collections.jsonl"
    log info "qdrant collection ${collection}: ${after} points"
}

backup_qdrant() {
    : >"${WORK}/collections.jsonl"
    collections=$(qdrant_collections)

    for collection in ${collections}; do
        backup_collection "${collection}"
    done

    log info "qdrant: $(wc -l <"${WORK}/collections.jsonl" | tr -d ' ') collection(s)"
}

backup_postgres() {
    # Without --enable-row-security pg_dump turns row security off, which fails on every table
    # whose row-level security applies to the backup role; its read policies cover every row.
    pg_dump --format=custom --no-password --enable-row-security --file="${WORK}/postgres.dump"

    dump_table_counts "${WORK}/postgres.dump" |
        jq -R -s 'split("\n") | map(select(length > 0) | split("\t") | {(.[0]): (.[1] | tonumber)}) | add // {}' \
            >"${WORK}/tables.json"
    MIGRATION_VERSION=$(dump_migration_version "${WORK}/postgres.dump")

    [ -n "${MIGRATION_VERSION}" ] || fail "the dump holds no applied migration: is the schema migrated?"

    encrypt "${STAGING}/postgres.dump.age" <"${WORK}/postgres.dump"
    rm -f "${WORK}/postgres.dump"
    log info "postgresql ${PGDATABASE}: $(jq 'length' "${WORK}/tables.json") tables, migration ${MIGRATION_VERSION}"
}

# Read after the dump, so it covers at least every erasure the dump holds. A restore of an
# OLDER backup re-applies the journals of every newer one.
backup_erasure_journal() {
    JOURNAL_TAKEN_AT=$(now_utc)

    psql --no-psqlrc --no-password --quiet --tuples-only --no-align -v ON_ERROR_STOP=1 >"${WORK}/erasures.jsonl" <<'SQL'
SET TIME ZONE 'UTC';
SELECT json_build_object('type', 'user', 'tenant_id', tenant_id, 'user_id', id, 'erased_at', erased_at)
FROM users WHERE status = 'erased'
UNION ALL
SELECT json_build_object('type', 'template', 'template_id', id, 'revoked_at', revoked_at)
FROM templates WHERE status = 'revoked'
UNION ALL
SELECT json_build_object('type', 'terminal', 'id', id, 'status', status)
FROM terminals WHERE status <> 'active';
SQL

    JOURNAL_ENTRIES=$(grep -c . "${WORK}/erasures.jsonl" || true)
    encrypt "${STAGING}/erasures.jsonl.age" <"${WORK}/erasures.jsonl"
    rm -f "${WORK}/erasures.jsonl"
    log info "erasure journal: ${JOURNAL_ENTRIES} entries"
}

write_manifest() {
    : >"${WORK}/artifacts.jsonl"

    for file in "${STAGING}"/*.age; do
        name=$(basename "${file}")

        jq -cn --arg file "${name}" --argjson bytes "$(size_of "${file}")" \
            --arg sha256 "$(sha256_of "${file}")" \
            '{file: $file, bytes: $bytes, sha256: $sha256}' >>"${WORK}/artifacts.jsonl"
    done

    jq -n \
        --arg stamp "${STAMP}" \
        --arg created_at "${CREATED_AT}" \
        --arg finished_at "$(now_utc)" \
        --arg journal_taken_at "${JOURNAL_TAKEN_AT}" \
        --argjson journal_entries "${JOURNAL_ENTRIES}" \
        --arg database "${PGDATABASE}" \
        --arg migration "${MIGRATION_VERSION}" \
        --slurpfile tables "${WORK}/tables.json" \
        --slurpfile collections "${WORK}/collections.jsonl" \
        --slurpfile artifacts "${WORK}/artifacts.jsonl" \
        --rawfile recipients "${WORK}/recipients" \
        '{
            format_version: 1,
            stamp: $stamp,
            created_at: $created_at,
            finished_at: $finished_at,
            encryption: {tool: "age", recipients: ($recipients | split("\n") | map(select(length > 0)))},
            postgres: {database: $database, migration_version: ($migration | tonumber), tables: $tables[0]},
            qdrant: {collections: $collections},
            erasure_journal: {taken_at: $journal_taken_at, entries: $journal_entries, file: "erasures.jsonl.age"},
            artifacts: $artifacts
        }' >"${STAGING}/manifest.json"
}

prune() {
    keep="${FACEPAY_BACKUP_KEEP_COUNT:-14}"
    max_age_days="${FACEPAY_BACKUP_MAX_AGE_DAYS:-35}"

    if [ "${FACEPAY_BACKUP_PRUNE:-true}" != "true" ]; then
        log info "pruning disabled (FACEPAY_BACKUP_PRUNE=${FACEPAY_BACKUP_PRUNE})"

        return
    fi

    [ "${keep}" -ge 1 ] 2>/dev/null || fail "FACEPAY_BACKUP_KEEP_COUNT must be a whole number >= 1"
    [ "${max_age_days}" -ge 0 ] 2>/dev/null || fail "FACEPAY_BACKUP_MAX_AGE_DAYS must be a whole number >= 0"

    now=$(date -u +%s)
    index=0

    for directory in $(find "${BACKUP_DIR}" -mindepth 1 -maxdepth 1 -type d | sort -r); do
        stamp=$(basename "${directory}")

        printf '%s' "${stamp}" | grep -Eq "${STAMP_PATTERN}" || continue
        [ -f "${directory}/manifest.json" ] || continue

        taken=$(date -u -D %Y%m%dT%H%M%SZ -d "${stamp}" +%s)
        age_days=$(((now - taken) / 86400))
        index=$((index + 1))

        if [ "${index}" -gt "${keep}" ] ||
            { [ "${index}" -gt 1 ] && [ "${max_age_days}" -gt 0 ] && [ "${age_days}" -gt "${max_age_days}" ]; }; then
            rm -rf "${directory}"
            log info "pruned backup ${stamp} (position ${index}, ${age_days} days old)"
        fi
    done

    find "${BACKUP_DIR}" -mindepth 1 -maxdepth 1 -type d -name '*.partial' -mmin +1440 \
        -exec rm -rf {} + 2>/dev/null || true
}

backup_main() {
    TOOL_NAME=facepay-backup
    . /usr/local/lib/facepay/facepay-backup-lib.sh

    open_work_dir
    [ "$(stat -f -c %T "${WORK_ROOT}")" = "tmpfs" ] ||
        fail "${WORK_ROOT} is not a tmpfs: the plaintext dump and erasure journal would reach a disk; refusing to run"
    mkdir -p "${BACKUP_DIR}"
    exec 9>"${BACKUP_DIR}/.lock"
    flock -n 9 || fail "another backup is running"

    configure_recipients
    configure_postgres
    configure_qdrant

    STAMP=$(date -u +%Y%m%dT%H%M%SZ)
    CREATED_AT=$(now_utc)
    STAGING="${BACKUP_DIR}/${STAMP}.partial"

    [ ! -e "${BACKUP_DIR}/${STAMP}" ] || fail "backup ${STAMP} already exists"
    mkdir -p "${STAGING}"
    log info "backup ${STAMP} started into ${BACKUP_DIR}"

    backup_qdrant
    backup_postgres
    backup_erasure_journal
    write_manifest
    sync
    mv "${STAGING}" "${BACKUP_DIR}/${STAMP}"
    log info "backup ${STAMP} complete: $(du -sk "${BACKUP_DIR}/${STAMP}" | cut -f 1) KiB"

    prune
}
