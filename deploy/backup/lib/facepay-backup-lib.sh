# Shared helpers of facepay-backup and facepay-restore (sourced, not executed).
#
# Credentials never appear on a command line, in the environment of a child process or in a
# log line: the PostgreSQL password becomes a pgpass file and the Qdrant API key a curl header
# file, both in the private work directory (a tmpfs in compose), removed on exit.

set -eu
set -o pipefail
umask 077

BACKUP_DIR="${FACEPAY_BACKUP_DIR:-/backups}"
LOG_FILE="${FACEPAY_BACKUP_LOG_FILE:-/var/log/facepay/backup.jsonl}"
QDRANT_URL="${FACEPAY_BACKUP_QDRANT_URL:-http://qdrant:6333}"
WORK_ROOT="${FACEPAY_BACKUP_WORK_DIR:-/work}"
STAMP_PATTERN='^[0-9]{8}T[0-9]{6}Z$'
NAME_PATTERN='^[A-Za-z0-9_][A-Za-z0-9_.-]{0,254}$'
TABLE_PATTERN='^[a-z_][a-z0-9_]*\.[a-z_][a-z0-9_]*$'

export PGHOST="${PGHOST:-postgres}"
export PGPORT="${PGPORT:-5432}"
export PGCONNECT_TIMEOUT="${PGCONNECT_TIMEOUT:-10}"

now_utc() {
    date -u +%Y-%m-%dT%H:%M:%SZ
}

# One JSON line per event, to stderr and to the log file. Messages carry counts, names of
# collections and tables, file names and sizes; never a credential, an id of a person or data.
log() {
    level="$1"
    shift
    line=$(jq -cn \
        --arg timestamp "$(now_utc)" \
        --arg level "${level}" \
        --arg tool "${TOOL_NAME:-facepay-backup}" \
        --arg message "$*" \
        '{timestamp: $timestamp, level: $level, tool: $tool, message: $message}')

    printf '%s\n' "${line}" >&2

    if [ -n "${LOG_FILE}" ] && mkdir -p "$(dirname "${LOG_FILE}")" 2>/dev/null; then
        printf '%s\n' "${line}" >>"${LOG_FILE}" 2>/dev/null || true
    fi
}

fail() {
    log error "$*"
    exit 1
}

# The private work directory and its cleanup. Decrypted data only ever lands here.
open_work_dir() {
    mkdir -p "${WORK_ROOT}"
    WORK=$(mktemp -d "${WORK_ROOT}/run.XXXXXX")
    trap 'rm -rf "${WORK}"' EXIT
    trap 'exit 130' INT TERM
}

read_secret_file() {
    variable="$1"
    file="$2"

    [ -n "${file}" ] || fail "${variable} is not set"
    [ -r "${file}" ] || fail "${variable} names an unreadable file"

    value=$(tr -d '\r\n' <"${file}")

    [ -n "${value}" ] || fail "${variable} names an empty file"

    printf '%s' "${value}"
}

# libpq reads the password from PGPASSFILE; no password in an argument or the environment.
configure_postgres() {
    password=$(read_secret_file FACEPAY_BACKUP_PG_PASSWORD_FILE \
        "${FACEPAY_BACKUP_PG_PASSWORD_FILE:-/run/secrets/backup_db_password}")
    escaped=$(printf '%s' "${password}" | sed 's/\\/\\\\/g; s/:/\\:/g')

    [ -n "${PGUSER:-}" ] || fail "PGUSER is not set"
    [ -n "${PGDATABASE:-}" ] || fail "PGDATABASE is not set"

    printf '*:*:*:%s:%s\n' "${PGUSER}" "${escaped}" >"${WORK}/pgpass"
    export PGPASSFILE="${WORK}/pgpass"
    unset PGPASSWORD
}

configure_qdrant() {
    : >"${WORK}/qdrant-headers"

    if [ -n "${FACEPAY_BACKUP_QDRANT_API_KEY_FILE:-}" ]; then
        key=$(read_secret_file FACEPAY_BACKUP_QDRANT_API_KEY_FILE \
            "${FACEPAY_BACKUP_QDRANT_API_KEY_FILE}")
        printf 'api-key: %s\n' "${key}" >"${WORK}/qdrant-headers"
    fi

    : >"${WORK}/qdrant-curlrc"

    if [ -n "${FACEPAY_BACKUP_QDRANT_CA_FILE:-}" ]; then
        printf 'cacert = "%s"\n' "${FACEPAY_BACKUP_QDRANT_CA_FILE}" >"${WORK}/qdrant-curlrc"
    fi
}

# curl against Qdrant: fails on an HTTP error, never prints the headers.
qdrant() {
    method="$1"
    path="$2"
    shift 2

    curl --config "${WORK}/qdrant-curlrc" --silent --show-error --fail-with-body \
        --max-time "${FACEPAY_BACKUP_QDRANT_TIMEOUT_SECONDS:-1800}" \
        -H "@${WORK}/qdrant-headers" -X "${method}" "${QDRANT_URL}${path}" "$@"
}

qdrant_json() {
    method="$1"
    path="$2"
    body="$3"

    qdrant "${method}" "${path}" -H 'Content-Type: application/json' --data "${body}"
}

qdrant_collections() {
    qdrant GET /collections | jq -r '.result.collections[].name' | sort
}

qdrant_count() {
    qdrant_json POST "/collections/$1/points/count" '{"exact": true}' | jq -r '.result.count'
}

check_name() {
    printf '%s' "$1" | grep -Eq "${NAME_PATTERN}" || fail "invalid collection name in input"
}

check_stamp() {
    printf '%s' "$1" | grep -Eq "${STAMP_PATTERN}" || fail "invalid backup stamp"
}

check_table() {
    printf '%s' "$1" | grep -Eq "${TABLE_PATTERN}" || fail "invalid table name in input"
}

# Row counts per table and the newest applied migration, read from the dump itself so that
# they describe exactly the data in it: `pg_restore --data-only` prints one COPY block per
# table with one line per row (COPY text format escapes newlines inside values).
dump_table_counts() {
    pg_restore --data-only --file=- "$1" | awk '
        /^COPY / { table = $2; rows = 0; inside = 1; next }
        inside && $0 == "\\." { print table "\t" rows; inside = 0; next }
        inside { rows++ }
    '
}

dump_migration_version() {
    pg_restore --data-only --table=_sqlx_migrations --file=- "$1" | awk -F '\t' '
        /^COPY / { inside = 1; next }
        inside && $0 == "\\." { inside = 0; next }
        inside && $4 == "t" && $1 > best { best = $1 }
        END { if (best != "") print best }
    '
}

sha256_of() {
    sha256sum "$1" | cut -d ' ' -f 1
}

size_of() {
    stat -c %s "$1"
}
