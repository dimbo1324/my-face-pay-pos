# facepay-restore: verified restore of one backup with later erasures re-applied.
# Sourced by its entry script: the functions, then the main sequence.

sql() {
    database="$1"
    shift

    psql --no-psqlrc --no-password --quiet --tuples-only --no-align -v ON_ERROR_STOP=1 \
        --dbname="${database}" "$@"
}

check_preconditions() {
    [ -n "${TARGET_DB}" ] || fail "FACEPAY_RESTORE_TARGET_DATABASE (or PGDATABASE) is not set"
    printf '%s' "${TARGET_DB}" | grep -Eq "${DB_PATTERN}" || fail "invalid target database name"
    printf '%s' "${DATABASE_OWNER}" | grep -Eq "${DB_PATTERN}" || fail "invalid database owner name"
    [ -r "${IDENTITY}" ] || fail "the age identity is not readable at FACEPAY_RESTORE_AGE_IDENTITY_FILE"

    if [ -z "${ERASURES_FILE}" ] && [ "${NO_LATER_ERASURES}" != "true" ]; then
        fail "say where the erasures after the newest backup come from: FACEPAY_RESTORE_ERASURES_FILE, or FACEPAY_RESTORE_NO_LATER_ERASURES=true if there were none"
    fi

    STAGING_DB="${TARGET_DB}_restore"
}

resolve_backup() {
    requested="$1"

    if [ "${requested}" = "latest" ]; then
        requested=$(complete_backups | tail -n 1)
        [ -n "${requested}" ] || fail "no complete backup in ${BACKUP_DIR}"
    fi

    check_stamp "${requested}"
    STAMP="${requested}"
    SOURCE="${BACKUP_DIR}/${STAMP}"
    MANIFEST="${SOURCE}/manifest.json"

    [ -f "${MANIFEST}" ] || fail "backup ${STAMP} has no manifest"
    [ "$(jq -r '.format_version' "${MANIFEST}")" = "1" ] || fail "unsupported manifest format"
}

complete_backups() {
    find "${BACKUP_DIR}" -mindepth 1 -maxdepth 1 -type d | while read -r directory; do
        stamp=$(basename "${directory}")

        if printf '%s' "${stamp}" | grep -Eq "${STAMP_PATTERN}" && [ -f "${directory}/manifest.json" ]; then
            printf '%s\n' "${stamp}"
        fi
    done | sort
}

# Size and SHA-256 of one artifact against its manifest entry.
verify_artifact() {
    directory="$1"
    file="$2"
    entry=$(jq -c --arg file "${file}" '.artifacts[] | select(.file == $file)' "${directory}/manifest.json")

    printf '%s' "${file}" | grep -Eq "${ARTIFACT_PATTERN}" || fail "invalid artifact name in a manifest"
    [ -n "${entry}" ] || fail "$(basename "${directory}")/${file} is not listed in its manifest"
    [ -f "${directory}/${file}" ] || fail "$(basename "${directory}")/${file} is missing"
    [ "$(size_of "${directory}/${file}")" = "$(printf '%s' "${entry}" | jq -r '.bytes')" ] ||
        fail "$(basename "${directory}")/${file}: size differs from the manifest; refusing to restore"
    [ "$(sha256_of "${directory}/${file}")" = "$(printf '%s' "${entry}" | jq -r '.sha256')" ] ||
        fail "$(basename "${directory}")/${file}: SHA-256 differs from the manifest; refusing to restore"
}

verify_backup() {
    files=$(jq -r '.artifacts[].file' "${MANIFEST}")

    for file in ${files}; do
        verify_artifact "${SOURCE}" "${file}"
    done

    for file in postgres.dump.age $(jq -r '.qdrant.collections[].file' "${MANIFEST}"); do
        printf '%s\n' ${files} | grep -qx "${file}" || fail "${file} is not listed in the manifest"
    done

    log info "backup ${STAMP}: $(printf '%s\n' ${files} | grep -c .) artifacts match the manifest"
}

decrypt() {
    age --decrypt --identity "${IDENTITY}" "$1"
}

# The erasures after this backup: the journals of every newer backup and the operator's file.
collect_erasures() {
    : >"${WORK}/erasures.jsonl"
    newer=0

    for stamp in $(complete_backups); do
        [ "${stamp}" \> "${STAMP}" ] || continue

        journal=$(jq -r '.erasure_journal.file' "${BACKUP_DIR}/${stamp}/manifest.json")

        verify_artifact "${BACKUP_DIR}/${stamp}" "${journal}"
        decrypt "${BACKUP_DIR}/${stamp}/${journal}" >>"${WORK}/erasures.jsonl"
        newer=$((newer + 1))
    done

    if [ -n "${ERASURES_FILE}" ]; then
        [ -r "${ERASURES_FILE}" ] || fail "FACEPAY_RESTORE_ERASURES_FILE is not readable"
        tr -d '\r' <"${ERASURES_FILE}" >>"${WORK}/erasures.jsonl"
    fi

    jq -s -e --arg uuid "${UUID_PATTERN}" '
        all(.[];
            (.type == "user" and (.tenant_id | test($uuid)) and (.user_id | test($uuid))
                and (.erased_at | type == "string"))
            or (.type == "template" and (.template_id | test($uuid))
                and (.revoked_at | type == "string"))
            or (.type == "terminal" and (.id | test($uuid))
                and (.status == "revoked" or .status == "suspended")))
    ' "${WORK}/erasures.jsonl" >/dev/null || fail "the erasure input holds a malformed entry"

    jq -r 'select(.type == "user") | [.tenant_id, .user_id, .erased_at] | @csv' \
        "${WORK}/erasures.jsonl" >"${WORK}/erased-users.csv"
    jq -r 'select(.type == "template") | [.template_id, .revoked_at] | @csv' \
        "${WORK}/erasures.jsonl" >"${WORK}/revoked-templates.csv"

    jq -r 'select(.type == "terminal") | [.id, .status] | @csv'         "${WORK}/erasures.jsonl" >"${WORK}/terminal-statuses.csv"

    ERASED_USERS=$(grep -c . "${WORK}/erased-users.csv" || true)
    REVOKED_TEMPLATES=$(grep -c . "${WORK}/revoked-templates.csv" || true)
    TERMINAL_STATUSES=$(grep -c . "${WORK}/terminal-statuses.csv" || true)
    log info "erasures to re-apply: ${ERASED_USERS} users, ${REVOKED_TEMPLATES} templates, ${TERMINAL_STATUSES} terminal statuses, from ${newer} newer backup(s) and $([ -n "${ERASURES_FILE}" ] && echo 'the operator file' || echo 'no operator file (none declared)')"
}

database_exists() {
    sql "${ADMIN_DB}" -v name="$1" <<'SQL'
SELECT count(*) FROM pg_database WHERE datname = :'name';
SQL
}

check_targets() {
    TARGET_EXISTS=$(database_exists "${TARGET_DB}")

    if [ "${TARGET_EXISTS}" = "1" ]; then
        tables=$(sql "${TARGET_DB}" -c "SELECT count(*) FROM pg_tables WHERE schemaname = 'public'")

        if [ "${tables}" != "0" ] && [ "${REPLACE}" != "true" ]; then
            fail "database ${TARGET_DB} already holds ${tables} tables; set FACEPAY_RESTORE_REPLACE=true to replace it"
        fi
    fi

    existing=$(qdrant_collections)

    for collection in $(jq -r '.qdrant.collections[].name' "${MANIFEST}"); do
        check_name "${collection}"

        if printf '%s\n' ${existing} | grep -qx "${collection}"; then
            points=$(qdrant_count "${collection}")

            if [ "${points}" != "0" ] && [ "${REPLACE}" != "true" ]; then
                fail "qdrant collection ${collection} already holds ${points} points; set FACEPAY_RESTORE_REPLACE=true to replace it"
            fi
        fi
    done
}

restore_postgres() {
    sql "${ADMIN_DB}" -v staging="${STAGING_DB}" -v owner="${DATABASE_OWNER}" <<'SQL'
DROP DATABASE IF EXISTS :"staging" WITH (FORCE);
CREATE DATABASE :"staging" OWNER :"owner";
SQL

    decrypt "${SOURCE}/postgres.dump.age" |
        pg_restore --exit-on-error --no-password --dbname="${STAGING_DB}"

    suspend_forced_row_security

    for table in $(jq -r '.postgres.tables | keys[]' "${MANIFEST}"); do
        check_table "${table}"
        expected=$(jq -r --arg table "${table}" '.postgres.tables[$table]' "${MANIFEST}")
        actual=$(sql "${STAGING_DB}" -c "SELECT count(*) FROM ${table}")

        [ "${actual}" = "${expected}" ] ||
            fail "table ${table}: ${actual} rows restored, the backup holds ${expected}"
    done

    expected=$(jq -r '.postgres.migration_version' "${MANIFEST}")
    actual=$(sql "${STAGING_DB}" -c "SELECT max(version) FROM _sqlx_migrations WHERE success")

    [ "${actual}" = "${expected}" ] ||
        fail "migration version ${actual} restored, the backup holds ${expected}"

    audit=$(sql "${STAGING_DB}" -c "SELECT count(*) || ' events, newest ' || coalesce(to_char(max(occurred_at) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), 'none') FROM audit_events")
    MIGRATION_VERSION="${actual}"
    log info "postgresql restored into ${STAGING_DB}: $(jq '.postgres.tables | length' "${MANIFEST}") tables match, migration ${actual}, audit trail readable (${audit})"
}

restore_qdrant() {
    for entry in $(jq -c '.qdrant.collections[]' "${MANIFEST}"); do
        collection=$(printf '%s' "${entry}" | jq -r '.name')
        expected=$(printf '%s' "${entry}" | jq -r '.points')
        file=$(printf '%s' "${entry}" | jq -r '.file')

        check_name "${collection}"
        decrypt "${SOURCE}/${file}" >"${WORK}/snapshot"
        qdrant POST "/collections/${collection}/snapshots/upload?priority=snapshot&wait=true" \
            -F "snapshot=@${WORK}/snapshot" >/dev/null
        rm -f "${WORK}/snapshot"

        actual=$(qdrant_count "${collection}")

        [ "${actual}" = "${expected}" ] ||
            fail "qdrant collection ${collection}: ${actual} points restored, the backup holds ${expected}"
        log info "qdrant collection ${collection} restored: ${actual} points"
    done
}

# The erase semantics of PostgresDirectory::erase_user and the bank channel, with the original
# erasure moments: the user is erased (name removed), every template of an erased user is
# revoked, the revoked templates of the journal are revoked, and the bank link of an erased
# user is removed. Consents and audit events stay, as after a live erasure.
reapply_erasures() {
    result=$(sql "${STAGING_DB}" <<SQL
BEGIN;
CREATE TEMP TABLE restore_erased_users (tenant_id uuid NOT NULL, user_id uuid NOT NULL, erased_at timestamptz NOT NULL) ON COMMIT DROP;
CREATE TEMP TABLE restore_revoked_templates (template_id uuid NOT NULL, revoked_at timestamptz NOT NULL) ON COMMIT DROP;
CREATE TEMP TABLE restore_terminal_statuses (id uuid NOT NULL, status text NOT NULL) ON COMMIT DROP;
\copy restore_erased_users FROM '${WORK}/erased-users.csv' WITH (FORMAT csv)
\copy restore_revoked_templates FROM '${WORK}/revoked-templates.csv' WITH (FORMAT csv)
\copy restore_terminal_statuses FROM '${WORK}/terminal-statuses.csv' WITH (FORMAT csv)
WITH changed AS (
    UPDATE users u SET status = 'erased', display_name = NULL, erased_at = e.erased_at
    FROM restore_erased_users e
    WHERE u.id = e.user_id AND u.tenant_id = e.tenant_id AND u.status <> 'erased'
    RETURNING 1
) SELECT 'users_erased=' || count(*) FROM changed;
WITH changed AS (
    UPDATE templates t SET status = 'revoked', revoked_at = u.erased_at
    FROM users u
    WHERE u.id = t.user_id AND u.status = 'erased' AND t.status = 'active'
    RETURNING 1
) SELECT 'templates_of_erased_users_revoked=' || count(*) FROM changed;
WITH changed AS (
    UPDATE templates t SET status = 'revoked', revoked_at = r.revoked_at
    FROM restore_revoked_templates r
    WHERE t.id = r.template_id AND t.status = 'active'
    RETURNING 1
) SELECT 'templates_revoked=' || count(*) FROM changed;
WITH changed AS (
    DELETE FROM bank_customers c USING users u
    WHERE u.id = c.user_id AND u.status = 'erased'
    RETURNING 1
) SELECT 'bank_links_removed=' || count(*) FROM changed;
-- Terminals: run as the owner after the data load, so terminals_guard (restored with the
-- schema) judges each move: active -> suspended, active|suspended -> revoked. Revoked is final
-- and never touched; suspended is applied first so a revoked entry for the same terminal wins.
WITH changed AS (
    UPDATE terminals t SET status = 'suspended'
    WHERE t.status = 'active'
      AND EXISTS (SELECT 1 FROM restore_terminal_statuses s WHERE s.id = t.id AND s.status = 'suspended')
      AND NOT EXISTS (SELECT 1 FROM restore_terminal_statuses s WHERE s.id = t.id AND s.status = 'revoked')
    RETURNING 1
) SELECT 'terminals_suspended=' || count(*) FROM changed;
WITH changed AS (
    UPDATE terminals t SET status = 'revoked'
    WHERE t.status <> 'revoked'
      AND EXISTS (SELECT 1 FROM restore_terminal_statuses s WHERE s.id = t.id AND s.status = 'revoked')
    RETURNING 1
) SELECT 'terminals_revoked=' || count(*) FROM changed;
COMMIT;
SQL
)
    ERASURE_RESULT=$(printf '%s' "${result}" | tr '\n' ' ')
    log info "erasures re-applied: ${ERASURE_RESULT}"
}

point_ids() {
    collection="$1"
    offset=null
    : >"${WORK}/points"

    while :; do
        body=$(jq -cn --argjson offset "${offset}" \
            '{limit: 1000, with_payload: false, with_vector: false} + (if $offset == null then {} else {offset: $offset} end)')
        response=$(qdrant_json POST "/collections/${collection}/points/scroll" "${body}")

        printf '%s' "${response}" | jq -r '.result.points[].id | tostring' >>"${WORK}/points"
        offset=$(printf '%s' "${response}" | jq -c '.result.next_page_offset')
        [ "${offset}" != "null" ] || break
    done

    sort -u "${WORK}/points"
}

active_template_ids() {
    sql "${STAGING_DB}" -v collection="$1" <<'SQL' | sort -u
SELECT t.id FROM templates t JOIN users u ON u.id = t.user_id
WHERE t.qdrant_collection = :'collection' AND t.status = 'active' AND u.status <> 'erased';
SQL
}

delete_points() {
    collection="$1"
    file="$2"
    total=$(grep -c . "${file}" || true)
    start=1

    while [ "${start}" -le "${total}" ]; do
        end=$((start + 255))
        body=$(sed -n "${start},${end}p" "${file}" | jq -R . | jq -cs '{points: .}')

        qdrant_json POST "/collections/${collection}/points/delete?wait=true" "${body}" >/dev/null
        start=$((end + 1))
    done
}

# Rule: after a restore Qdrant holds a vector only for an active template of a user who is
# not erased. Everything else is deleted, whatever the reason it is there.
reconcile_vectors() {
    REMOVED_VECTORS=0
    collections=$(qdrant_collections)

    for collection in ${collections}; do
        check_name "${collection}"
        point_ids "${collection}" >"${WORK}/present"
        active_template_ids "${collection}" >"${WORK}/active"
        comm -23 "${WORK}/present" "${WORK}/active" >"${WORK}/stale"
        stale=$(grep -c . "${WORK}/stale" || true)

        delete_points "${collection}" "${WORK}/stale"
        point_ids "${collection}" >"${WORK}/present"

        left=$(comm -23 "${WORK}/present" "${WORK}/active" | grep -c . || true)
        missing=$(comm -13 "${WORK}/present" "${WORK}/active" | grep -c . || true)

        [ "${left}" = "0" ] || fail "qdrant collection ${collection}: ${left} vectors without an active template remain"
        [ "${missing}" = "0" ] ||
            log warn "qdrant collection ${collection}: ${missing} active templates have no vector (enrolled between the snapshot and the dump); those users must enrol again"

        REMOVED_VECTORS=$((REMOVED_VECTORS + stale))
        log info "qdrant collection ${collection}: ${stale} vectors removed, $(grep -c . "${WORK}/present" || true) remain"
    done

    sql "${STAGING_DB}" -c "UPDATE templates SET vector_removed_at = now() WHERE status = 'revoked' AND vector_removed_at IS NULL" >/dev/null
}

verify_erasure_invariants() {
    violations=$(sql "${STAGING_DB}" <<'SQL'
SELECT (SELECT count(*) FROM templates t JOIN users u ON u.id = t.user_id
        WHERE u.status = 'erased' AND t.status = 'active')
     + (SELECT count(*) FROM bank_customers c JOIN users u ON u.id = c.user_id
        WHERE u.status = 'erased')
     + (SELECT count(*) FROM templates WHERE status = 'revoked' AND vector_removed_at IS NULL);
SQL
)

    [ "${violations}" = "0" ] || fail "${violations} erasure invariant violations after the re-application"

    if [ -s "${WORK}/erased-users.csv" ]; then
        not_erased=$(sql "${STAGING_DB}" <<SQL
CREATE TEMP TABLE check_erased (tenant_id uuid, user_id uuid, erased_at timestamptz);
\copy check_erased FROM '${WORK}/erased-users.csv' WITH (FORMAT csv)
SELECT count(*) FROM users u JOIN check_erased e ON e.user_id = u.id WHERE u.status <> 'erased';
SQL
)

        [ "${not_erased}" = "0" ] || fail "${not_erased} users of the erasure input are not erased"
    fi

    if [ -s "${WORK}/terminal-statuses.csv" ]; then
        resurrected=$(sql "${STAGING_DB}" <<SQL
CREATE TEMP TABLE check_terminals (id uuid, status text);
\copy check_terminals FROM '${WORK}/terminal-statuses.csv' WITH (FORMAT csv)
SELECT count(*) FROM terminals t JOIN check_terminals c ON c.id = t.id
WHERE (c.status = 'revoked' AND t.status <> 'revoked')
   OR (c.status = 'suspended' AND t.status = 'active');
SQL
)

        [ "${resurrected}" = "0" ] ||
            fail "${resurrected} terminals revoked or suspended in the erasure input are still usable; refusing to promote"
    fi

    log info "erasure invariants hold: no active template, bank link or vector of an erased user, no revoked or suspended terminal active"
}

# Row-level security is forced on the tenant tables, owner included, so the checks and the
# erasure re-application below would see no rows as the owner. They run with the force lifted
# on the staging database only; promote() refuses to go on unless every table is forced again.
suspend_forced_row_security() {
    sql "${STAGING_DB}" -c "SELECT n.nspname || '.' || c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE c.relkind = 'r' AND c.relforcerowsecurity ORDER BY 1"         >"${WORK}/forced-tables"

    for table in $(cat "${WORK}/forced-tables"); do
        check_table "${table}"
        sql "${STAGING_DB}" -c "ALTER TABLE ${table} NO FORCE ROW LEVEL SECURITY" >/dev/null
    done

    log info "row-level security force lifted on $(wc -l <"${WORK}/forced-tables" | tr -d ' ') staging table(s) for the checks"
}

reinstate_forced_row_security() {
    for table in $(cat "${WORK}/forced-tables"); do
        check_table "${table}"
        sql "${STAGING_DB}" -c "ALTER TABLE ${table} FORCE ROW LEVEL SECURITY" >/dev/null
    done

    expected=$(wc -l <"${WORK}/forced-tables" | tr -d ' ')
    actual=$(sql "${STAGING_DB}" -c "SELECT count(*) FROM pg_class WHERE relkind = 'r' AND relforcerowsecurity")

    [ "${actual}" = "${expected}" ] ||
        fail "row-level security is forced on ${actual} staging tables, the backup had ${expected}; refusing to promote"

    log info "row-level security forced again on ${actual} staging table(s)"
}

promote() {
    sql "${ADMIN_DB}" -v staging="${STAGING_DB}" -v target="${TARGET_DB}" <<'SQL'
DROP DATABASE IF EXISTS :"target" WITH (FORCE);
ALTER DATABASE :"staging" RENAME TO :"target";
SQL

    log info "database ${STAGING_DB} promoted to ${TARGET_DB}"
}

write_report() {
    report="$(dirname "${LOG_FILE}")/restore-$(date -u +%Y%m%dT%H%M%SZ).json"

    jq -n \
        --arg backup "${STAMP}" \
        --arg finished_at "$(now_utc)" \
        --arg database "${TARGET_DB}" \
        --arg migration "${MIGRATION_VERSION}" \
        --arg erasures "${ERASURE_RESULT}" \
        --argjson erased_users "${ERASED_USERS}" \
        --argjson revoked_templates "${REVOKED_TEMPLATES}"         --argjson terminal_statuses "${TERMINAL_STATUSES}" \
        --argjson removed_vectors "${REMOVED_VECTORS}" \
        --slurpfile manifest "${MANIFEST}" \
        '{
            backup: $backup,
            finished_at: $finished_at,
            database: $database,
            migration_version: ($migration | tonumber),
            tables: $manifest[0].postgres.tables,
            collections: $manifest[0].qdrant.collections,
            erasure_input: {users: $erased_users, templates: $revoked_templates, terminals: $terminal_statuses},
            erasures_reapplied: $erasures,
            vectors_removed: $removed_vectors,
            verified: true
        }' >"${report}" 2>/dev/null || log warn "the restore report could not be written"
}

restore_main() {
    TOOL_NAME=facepay-restore
    . /usr/local/lib/facepay/facepay-backup-lib.sh

    IDENTITY="${FACEPAY_RESTORE_AGE_IDENTITY_FILE:-/run/secrets/age_identity}"
    TARGET_DB="${FACEPAY_RESTORE_TARGET_DATABASE:-${PGDATABASE:-}}"
    ADMIN_DB="${FACEPAY_RESTORE_ADMIN_DATABASE:-postgres}"
    DATABASE_OWNER="${FACEPAY_RESTORE_DATABASE_OWNER:-${PGUSER:-}}"
    REPLACE="${FACEPAY_RESTORE_REPLACE:-false}"
    ERASURES_FILE="${FACEPAY_RESTORE_ERASURES_FILE:-}"
    NO_LATER_ERASURES="${FACEPAY_RESTORE_NO_LATER_ERASURES:-false}"
    DB_PATTERN='^[a-z_][a-z0-9_]{0,40}$'
    ARTIFACT_PATTERN='^[A-Za-z0-9_][A-Za-z0-9_.-]*\.age$'
    UUID_PATTERN='^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'

    [ "$#" -eq 1 ] || fail "usage: facepay-restore <UTC stamp | latest>"

    open_work_dir
    check_preconditions
    configure_postgres
    configure_qdrant
    resolve_backup "$1"
    log info "restore of backup ${STAMP} into database ${TARGET_DB} started"
    verify_backup
    collect_erasures
    check_targets
    restore_postgres
    restore_qdrant
    reapply_erasures
    reconcile_vectors
    verify_erasure_invariants
    reinstate_forced_row_security
    promote
    write_report
    log info "restore of backup ${STAMP} complete and verified; the stack may be started"
}
