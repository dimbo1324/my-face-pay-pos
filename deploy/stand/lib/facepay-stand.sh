# The work of deploy/stand/facepay-stand (the entry point), sourced by it: constants, one
# function per command and the dispatch. Full instruction: docs/architecture/deployment.md.
set -euo pipefail

readonly ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
readonly SELF="$ROOT/deploy/stand/facepay-stand"
readonly ENV_FILE="out/stand/stand.env"
# Written by `admin`: the console's administrator; its presence adds docker-compose.stand-admin.yml.
readonly ADMIN_ENV_FILE="out/stand/admin.env"
readonly LOG_DIR="out/logs/stand"
# A second stand on one machine (or a fresh one beside old data volumes) takes another name.
readonly PROJECT="${FACEPAY_STAND_PROJECT:-facepay-stand}"
# Prometheus, Grafana and the hardware exporters run with the stand unless this is `off`.
readonly MONITORING="${FACEPAY_STAND_MONITORING:-on}"
readonly TOOLS_IMAGE="facepay/stand-tools:local"
readonly PYTHON_IMAGE="python:3.14.7-slim-trixie"
readonly SERVICE_UID=65532
readonly GATEWAY_PORT=8443
readonly DEBUG_APK="mobile-app/app/build/outputs/apk/debug/app-debug.apk"
readonly MODELS=(
  face_recognition_sface_2021dec.onnx
  face_detection_yunet_2023mar.onnx
  liveness_minifasnet_v2_2.7_80x80.onnx
  liveness_minifasnet_v1se_4.0_80x80.onnx
)

cd "$ROOT"

# Git Bash on Windows (used to try the stand on a workstation) rewrites container paths.
export MSYS_NO_PATHCONV=1
MOUNT_ROOT="$(pwd -W 2>/dev/null || pwd)"
readonly MOUNT_ROOT

usage() {
  cat <<'USAGE'
Usage: deploy/stand/facepay-stand <command>

  up --host HOST [--host HOST]...   generate what is missing (secrets, certificates, models),
                                    apply migrations and start the stand; HOST is the name or
                                    IP address the terminals dial (it goes into the gateway's
                                    certificate)
  admin [--id OPERATOR]             give the web console an administrator (default `console`):
                                    certificate, the gateway's admin listener inside the compose
                                    network and the console's mTLS settings, so terminals, users
                                    and payments work there; restarts the gateway and the console
  terminal <id> [--enroll]          issue a terminal certificate (.p12) and register it in the
                                    demo tenant; --enroll registers it for enrollment
  apk --host HOST [--ca FILE] [--gateway-cert FILE] [--pin PIN]
                                    on a developer machine (Android SDK, JDK, Docker): build the
                                    debug APK that dials https://HOST:8443/ into dist/stand/;
                                    FILE defaults to the stand's out/pki/ca.crt and
                                    out/pki/server-gateway.crt, PIN to the gateway's pin
  models                            fetch and convert the models into models-storage/cache
  revoke <terminal-id> --list       the people that terminal enrolled (number, state, time)
  revoke <terminal-id> <number>     erase one person, as that terminal, through the gateway:
                                    templates, database row and audit event; <number> is the end
                                    of the id the terminal showed after enrollment
  mark <label> [note]               announce a session for the threshold report: genuine,
                                    impostor, photo, screen or print (optionally -suffix), or end
  calibrate                         export the audited identifications and write the threshold
                                    report into out/reports/calibration-*
  log-level off|important|all       how much the services log; restarts them (audit is unaffected)
  log-terminal [on|off|status]      interactive web log & flow terminal at http://127.0.0.1:8086
  status                            the containers of the stand, the monitoring included
                                    (Prometheus, Grafana, exporters; FACEPAY_STAND_MONITORING=off
                                    leaves it out)
  logs [service]                    follow the logs
  logs --save [service]             write the logs so far into out/logs/stand/compose-<stamp>.log
  down                              stop the stand; data volumes are kept

Every run writes a transcript into out/logs/stand/<command>-<UTC stamp>.log.
USAGE
}

utc_now() {
  date -u +%Y-%m-%dT%H:%M:%SZ
}

utc_stamp() {
  date -u +%Y%m%dT%H%M%SZ
}

say() {
  printf '\n==> %s %s\n' "$(utc_now)" "$*"
}

die() {
  printf 'facepay-stand: %s\n' "$*" >&2
  exit 1
}

is_windows() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) return 0 ;;
    *) return 1 ;;
  esac
}

# Paths handed to Windows programs (the JVM, Gradle) must be Windows paths; MSYS_NO_PATHCONV
# stops Git Bash from converting them on its own.
native_path() {
  local directory
  directory="$(cd "$(dirname "$1")" && (pwd -W 2>/dev/null || pwd))"
  printf '%s/%s' "$directory" "$(basename "$1")"
}

unix_path() {
  if command -v cygpath >/dev/null; then
    cygpath -u "$1"
  else
    printf '%s' "$1"
  fi
}

# A project name of its own: the stand never shares containers or volumes with a development
# stack on the same machine. The monitoring profile rides along with every command, so `down`
# and `status` cover it too.
compose() {
  local profiles=() files=(-f docker-compose.yml -f docker-compose.secure.yml -f docker-compose.stand.yml)
  local env_files=(--env-file "$ENV_FILE")

  [[ "$MONITORING" == off ]] || profiles=(--profile observability)
  if grep -qs '^FACEPAY_STAND_ADMIN_TENANT_ID=' "$ADMIN_ENV_FILE"; then
    env_files+=(--env-file "$ADMIN_ENV_FILE")
    files+=(-f docker-compose.stand-admin.yml)
  fi
  docker compose --project-name "$PROJECT" "${env_files[@]}" "${files[@]}" \
    "${profiles[@]}" "$@"
}

env_value() {
  sed -n "s/^$1=//p" "$ENV_FILE" | tail -n 1
}

TOOLS_BUILT=0

# Rebuilt once per run, so the tools always match the checked-out code; Docker's layer and
# cargo caches make an unchanged rebuild take seconds.
build_tools() {
  if ((TOOLS_BUILT == 0)); then
    say "building the tool image"
    docker build -q -f deploy/docker/stand-tools.Dockerfile -t "$TOOLS_IMAGE" . >/dev/null
    TOOLS_BUILT=1
  fi
}

tools() {
  build_tools
  docker run --rm -v "$MOUNT_ROOT:/src" "$TOOLS_IMAGE" "$@"
}

check_docker_daemon() {
  command -v docker >/dev/null || die "Docker is not installed"
  docker info >/dev/null 2>&1 || die "the Docker daemon is not reachable"
}

check_docker() {
  check_docker_daemon

  local version major minor
  version="$(docker compose version --short 2>/dev/null)" || die "Docker Compose v2 is missing"
  version="${version#v}"
  major="${version%%.*}"
  minor="${version#*.}"
  minor="${minor%%.*}"

  if ((major < 2 || (major == 2 && minor < 24))); then
    die "Docker Compose $version is too old; 2.24 or newer is needed"
  fi
}

cmd_models() {
  local missing=()

  for model in "${MODELS[@]}"; do
    [[ -f "models-storage/cache/$model" ]] || missing+=("$model")
  done

  if ((${#missing[@]} == 0)); then
    say "models present (the worker checks their SHA-256 when it starts)"
    return
  fi

  say "fetching the registered model files"
  docker run --rm -v "$MOUNT_ROOT:/src" "$PYTHON_IMAGE" \
    python -I /src/models-storage/fetch_models.py

  # The conversion checks its result against the worker's reference logits in
  # services/biometric-worker/tests/fixtures, so the whole repository is mounted.
  say "converting MiniFASNet to ONNX (downloads PyTorch for CPU, about 200 MB)"
  docker run --rm -v "$MOUNT_ROOT:/src" "$PYTHON_IMAGE" sh -c '
    pip install --quiet --no-cache-dir --root-user-action=ignore \
      --index-url https://download.pytorch.org/whl/cpu torch==2.15.0+cpu &&
    pip install --quiet --no-cache-dir --root-user-action=ignore \
      -r /src/models-storage/requirements-convert.txt &&
    python -I /src/models-storage/convert_to_onnx.py'

  for model in "${MODELS[@]}"; do
    [[ -f "models-storage/cache/$model" ]] || die "models-storage/cache/$model is still missing"
  done
}

cmd_up() {
  local hosts=()

  while (($#)); do
    case "$1" in
      --host)
        [[ $# -ge 2 ]] || die "--host needs a value"
        hosts+=(--host "$2")
        shift 2
        ;;
      *) die "unknown option $1 (see: facepay-stand help)" ;;
    esac
  done

  ((${#hosts[@]})) || die "name the address terminals dial: up --host <name or IP>"
  check_docker

  # An existing file keeps every secret; variables the templates gained since are added.
  if [[ -f "$ENV_FILE" ]]; then
    say "$ENV_FILE exists, kept (new variables are added)"
  else
    say "generating $ENV_FILE with fresh secrets"
  fi
  tools stand env

  # The tool container runs as root, so the files it writes belong to root. The five services run
  # as uid 65532 (distroless nonroot): their keys and the shared log directory are handed to it.
  say "certificates in out/pki/"
  tools stand pki "${hosts[@]}" --key-owner "$SERVICE_UID"

  mkdir -p out/logs/docker
  docker run --rm --entrypoint chown -v "$MOUNT_ROOT/out/logs/docker:/logs" "$TOOLS_IMAGE" \
    -R "$SERVICE_UID:$SERVICE_UID" /logs

  cmd_models

  say "building the images and starting the stand (the first build takes a while)"
  compose --profile app up -d --build
  ensure_monitor_role

  say "the stand is up"
  compose --profile app ps
  if [[ "$MONITORING" != off ]]; then
    cat <<MONITOR

Monitoring: Grafana at http://127.0.0.1:3000 (user $(env_value GRAFANA_ADMIN_USER), password
GRAFANA_ADMIN_PASSWORD in $ENV_FILE), dashboard FacePay / Hardware; Prometheus at
http://127.0.0.1:9090. Both listen on the loopback interface: ssh -L 3000:127.0.0.1:3000 <server>.
MONITOR
  fi
  cat <<NEXT

Next: register a terminal and install the app, see docs/architecture/deployment.md:
  deploy/stand/facepay-stand terminal pos-1
  deploy/stand/facepay-stand terminal pos-1-enroll --enroll
and, for the console's terminals, users and payments pages:
  deploy/stand/facepay-stand admin
NEXT
}

# The console acts as one named administrator (audited by the gateway under that id). Its
# certificate and key stay in out/pki/ (the key is readable by the services' uid only); the
# admin listener is not published, the console still listens on 127.0.0.1 only.
cmd_admin() {
  local operator=console tenant

  while (($#)); do
    case "$1" in
      --id)
        [[ $# -ge 2 ]] || die "--id needs a value"
        operator="$2"
        shift 2
        ;;
      *) die "unknown option $1 (see: facepay-stand help)" ;;
    esac
  done

  [[ "$operator" =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$ ]] || die "'$operator' is not an operator id"
  [[ -f "$ENV_FILE" ]] || die "run up first"
  check_docker

  tenant="$(psql_stand -tA <<'SQL' | tail -n 1
INSERT INTO tenants (name)
SELECT 'FacePay demo' WHERE NOT EXISTS (SELECT 1 FROM tenants WHERE name = 'FacePay demo');
SELECT id FROM tenants WHERE name = 'FacePay demo' ORDER BY created_at LIMIT 1;
SQL
  )"
  [[ "$tenant" =~ ^[0-9a-f]{8}-([0-9a-f]{4}-){3}[0-9a-f]{12}$ ]] || die "the demo tenant could not be read"

  tools stand admin --id "$operator" --key-owner "$SERVICE_UID"
  printf 'FACEPAY_STAND_ADMIN_TENANT_ID=%s\n' "$tenant" >>"$ADMIN_ENV_FILE"

  compose --profile app up -d gateway log-terminal
  say "the console administers as '$operator' on tenant $tenant: http://127.0.0.1:8086"
}

cmd_terminal() {
  local id="${1:-}"
  shift || true
  local enroll=()

  [[ -n "$id" ]] || die "terminal needs an id, for example: terminal pos-1"
  [[ "${1:-}" == "--enroll" ]] && enroll=(--enroll)
  [[ -f "$ENV_FILE" ]] || die "run up first"

  if [[ -f "out/pki/terminal-$id.crt" ]]; then
    say "out/pki/terminal-$id.crt exists, kept"
  else
    tools pki terminal "$id"
  fi

  tools stand register "$id" "${enroll[@]}"
  compose exec -T postgres psql -q -U "$(env_value POSTGRES_USER)" \
    -d "$(env_value POSTGRES_DB)" <"out/stand/register-$id.sql"

  say "terminal $id registered"
  tools pki pin out/pki/server-gateway.crt
  cat <<DONE

Give the device out/pki/terminal-$id.p12 with the password in out/pki/terminal-$id.p12.password
and the pin above, as described in docs/architecture/android.md.
DONE
}

# A database volume created before the monitoring role existed does not have it. The role
# script is idempotent (it creates what is missing and sets every password again from the
# secret files), so it runs once more against the running server.
ensure_monitor_role() {
  local present

  present="$(psql_stand -tAc "SELECT 1 FROM pg_roles WHERE rolname = 'facepay_monitor'")"
  if [[ "$present" != 1 ]]; then
    say "adding the monitoring role to the existing database"
    compose exec -T postgres sh /docker-entrypoint-initdb.d/10-facepay-roles.sh >/dev/null
  fi
}

psql_stand() {
  compose exec -T postgres psql -q -v ON_ERROR_STOP=1 -U "$(env_value POSTGRES_USER)" \
    -d "$(env_value POSTGRES_DB)" "$@"
}

# Terminal ids are labels: letters, digits, dashes; nothing else reaches SQL.
check_terminal_id() {
  [[ "$1" =~ ^[A-Za-z0-9][A-Za-z0-9-]{0,62}$ ]] || die "'$1' is not a terminal id"
}

# The people a terminal enrolled, newest first: only the last 8 characters of the id (the
# number the terminal shows after enrollment), the state and the time. Never a name.
list_enrolled() {
  local terminal="$1"

  psql_stand -P pager=off -v terminal="$terminal" <<'SQL'
SELECT right(u.id::text, 8) AS number,
       u.status,
       to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS enrolled_at
  FROM users u
  JOIN terminals t ON t.id = u.created_by_terminal
 WHERE t.name = :'terminal'
 ORDER BY u.created_at DESC
 LIMIT 20;
SQL
}

# The one user of this terminal whose id ends with the given characters; dies when there is
# none or several.
resolve_user() {
  local terminal="$1" tail="$2" found count

  found="$(psql_stand -tA -F ' ' -v terminal="$terminal" -v tail="$tail" <<'SQL'
SELECT u.id, u.status
  FROM users u
  JOIN terminals t ON t.id = u.created_by_terminal
 WHERE t.name = :'terminal' AND u.id::text LIKE '%' || :'tail';
SQL
  )"
  count="$(printf '%s\n' "$found" | grep -c . || true)"

  ((count == 1)) || die "$count people of terminal $terminal end with '$tail' (see: revoke $terminal --list)"
  printf '%s\n' "$found"
}

cmd_revoke() {
  local terminal="${1:-}" target="${2:-}" user status network resolved

  [[ -n "$terminal" && -n "$target" ]] ||
    die "usage: revoke <terminal-id> --list | revoke <terminal-id> <number shown at enrollment>"
  check_terminal_id "$terminal"
  [[ -f "$ENV_FILE" ]] || die "run up first"

  if [[ "$target" == "--list" ]]; then
    list_enrolled "$terminal"
    return
  fi

  [[ "$target" =~ ^[0-9a-fA-F-]{4,36}$ ]] || die "'$target' is not the number shown at enrollment"
  target="$(printf '%s' "$target" | tr 'A-F' 'a-f')"
  [[ -f "out/pki/terminal-$terminal.crt" ]] || die "no certificate for terminal $terminal in out/pki"

  resolved="$(resolve_user "$terminal" "$target")"
  read -r user status <<<"$resolved"
  [[ "$status" != "erased" ]] || die "that person is already erased"

  network="$(docker inspect -f '{{range $name, $net := .NetworkSettings.Networks}}{{$name}} {{end}}' \
    "$(compose --profile app ps -q gateway)" | awk '{print $1}')"
  [[ -n "$network" ]] || die "the gateway is not running: facepay-stand status"

  say "erasing the person ...${user: -8} of terminal $terminal through the gateway"
  docker run --rm --network "$network" \
    -v "$MOUNT_ROOT/out/pki:/pki:ro" -v "$MOUNT_ROOT/deploy/stand:/stand:ro" \
    "$PYTHON_IMAGE" python -I /stand/revoke.py \
    --host gateway --port "$GATEWAY_PORT" --ca /pki/ca.crt \
    --cert "/pki/terminal-$terminal.crt" --key "/pki/terminal-$terminal.key" "$user"

  verify_erasure "$user"
}

# What the stand's own tables say after the call; the audit row arrives through NATS, so it is
# waited for a few seconds.
verify_erasure() {
  local user="$1" state audited="" attempt

  state="$(psql_stand -tA -v user="$user" <<'SQL'
SELECT u.status
       || ' / active templates: ' || (SELECT count(*) FROM templates WHERE user_id = u.id AND status = 'active')
       || ' / vectors not removed: ' || (SELECT count(*) FROM templates WHERE user_id = u.id AND vector_removed_at IS NULL)
       || ' / name kept: ' || (u.display_name IS NOT NULL)
  FROM users u WHERE u.id = :'user';
SQL
  )"
  say "database: $state"

  for attempt in 1 2 3 4 5 6 7 8 9 10; do
    audited="$(psql_stand -tA -v user="$user" <<'SQL'
SELECT count(*) FROM audit_events WHERE user_id = :'user' AND kind = 'erasure';
SQL
    )"
    [[ "$audited" != "0" ]] && break
    sleep 1
  done

  say "audit: $audited erasure event(s) for this person"
  [[ "$state" == "erased / active templates: 0 / vectors not removed: 0 / name kept: false" ]] ||
    die "the person is not fully erased in the database"
  [[ "$audited" != "0" ]] || die "no erasure audit event arrived within 10 seconds (see logs audit-service)"
}

# Announce a kind of session; `calibrate` groups the audited identifications by these marks.
cmd_mark() {
  local label="${1:-}"
  shift || true

  [[ "$label" =~ ^(end|(genuine|impostor|photo|screen|print)(-[a-z0-9]+)*)$ && ${#label} -le 32 ]] ||
    die "mark needs: genuine, impostor, photo, screen or print (optionally with -suffix, e.g. impostor-anna), or end"
  mkdir -p out/stand
  printf '{"at":"%s","label":"%s","note":"%s"}\n' "$(utc_now)" "$label" \
    "$(printf '%s' "$*" | tr -d '"\\' | tr -c '[:print:]' ' ' | cut -c1-120)" >>out/stand/marks.jsonl
  say "mark '$label' written to out/stand/marks.jsonl"
}

# Export the audited identifications and build the threshold report from them and the marks.
cmd_calibrate() {
  local stamp target

  [[ -f "$ENV_FILE" ]] || die "run up first"
  [[ -s out/stand/marks.jsonl ]] || die "no marks yet: facepay-stand mark genuine | impostor | photo | screen | print"

  stamp="$(utc_stamp)"
  target="out/stand/audit-identifications-$stamp.jsonl"
  psql_stand -tA >"$target" <<'SQL'
SELECT row_to_json(e) FROM (
  SELECT to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') AS occurred_at,
         decision::text AS decision, reason, score, latency_ms
    FROM audit_events WHERE kind = 'identification' ORDER BY occurred_at
) e;
SQL
  say "$(wc -l <"$target" | tr -d ' ') identifications exported to $target (no person, no image, no vector)"
  tools calibration --events "$target"
}

# One switch for how much the services log: writes out/logs/docker/log-level (through the tool
# container, which may write there) and restarts the services, which read it when they start.
cmd_log_level() {
  local level="${1:-}"

  [[ "$level" =~ ^(off|important|all)$ ]] || die "log-level needs: off, important or all"
  [[ -f "$ENV_FILE" ]] || die "run up first"

  tools log-level "$level" --no-device
  compose --profile app restart gateway identity-service biometric-worker audit-service payment-adapter
  if compose --profile app ps --status running --services 2>/dev/null | grep -qx 'log-terminal'; then
    compose --profile app restart log-terminal
  fi
  say "the stand's services log at level '$level' (the audit trail is unaffected)"
}

cmd_log_terminal() {
  local action="${1:-status}"

  [[ -f "$ENV_FILE" ]] || die "run up first"

  case "$action" in
    on)
      compose --profile app up -d log-terminal
      say "log-terminal is running at http://127.0.0.1:8086"
      ;;
    off)
      compose --profile app stop log-terminal
      say "log-terminal stopped"
      ;;
    status)
      compose --profile app ps log-terminal
      printf 'URL: http://127.0.0.1:8086\n'
      ;;
    *)
      die "log-terminal needs: on, off or status"
      ;;
  esac
}

check_android_build() {
  [[ -x mobile-app/gradlew ]] || die "mobile-app/gradlew is missing or not executable"

  local java="java"

  if [[ -n "${JAVA_HOME:-}" ]]; then
    java="$(unix_path "$JAVA_HOME")/bin/java"
  fi

  "$java" -version >/dev/null 2>&1 || die "no JDK: set JAVA_HOME to a JDK 25 or put java on PATH"
  printf 'JDK: %s\n' "$("$java" -version 2>&1 | head -n 1)"

  local sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"

  if [[ -z "$sdk" && -f mobile-app/local.properties ]]; then
    sdk="$(sed -n '/^sdk\.dir=/{s/^sdk\.dir=//;s/\\:/:/g;s/\\\\/\\/g;p;}' \
      mobile-app/local.properties | tail -n 1)"
  fi

  [[ -n "$sdk" && -d "$(unix_path "$sdk")" ]] ||
    die "no Android SDK: set ANDROID_HOME (or sdk.dir in mobile-app/local.properties)"
  printf 'Android SDK: %s\n' "$sdk"
}

# The value xtask gives Gradle on Windows (Programs::java_tool_options): the JVM's loopback
# sockets fail in a long or non-ASCII temp directory. A value the developer set is kept.
windows_jvm_sockets() {
  is_windows || return 0
  [[ "${JAVA_TOOL_OPTIONS:-}" == *jdk.net.unixdomain.tmpdir* ]] && return 0

  local directory="$HOME/.android/tmp"
  local option

  mkdir -p "$directory"
  option="-Djdk.net.unixdomain.tmpdir=$(native_path "$directory")"
  JAVA_TOOL_OPTIONS="${JAVA_TOOL_OPTIONS:+$JAVA_TOOL_OPTIONS }$option"
  export JAVA_TOOL_OPTIONS
  printf 'JAVA_TOOL_OPTIONS gets %s (Gradle on Windows)\n' "$option"
}

certificate_field() {
  sed -n "s/^$1: //p" <<<"$2" | head -n 1
}

cmd_apk() {
  local host=""
  local ca="out/pki/ca.crt"
  local gateway_cert="out/pki/server-gateway.crt"
  local pins=""

  while (($#)); do
    case "$1" in
      --host | --ca | --gateway-cert | --pin) ;;
      *) die "unknown option $1 (see: facepay-stand help)" ;;
    esac

    [[ $# -ge 2 && -n "$2" ]] || die "$1 needs a value"

    case "$1" in
      --host) host="$2" ;;
      --ca) ca="$2" ;;
      --gateway-cert) gateway_cert="$2" ;;
      --pin) pins="$2" ;;
    esac

    shift 2
  done

  [[ -n "$host" ]] || die "name the address terminals dial: apk --host <name or IP>"
  [[ "$host" =~ ^[A-Za-z0-9.:-]+$ ]] || die "--host must be a DNS name or an IP address: $host"

  say "checking the Android build tools"
  check_android_build
  [[ -f "$ca" ]] ||
    die "no CA certificate at $ca: copy the stand's out/pki/ca.crt (public) here or pass --ca"
  [[ -f "$gateway_cert" ]] ||
    die "no gateway certificate at $gateway_cert: copy the stand's out/pki/server-gateway.crt \
(public) here or pass --gateway-cert"
  check_docker_daemon

  # The tool container sees the repository only, so both certificates are staged inside it; the
  # copies also record what the last APK was built with.
  local stage="out/stand/apk"

  mkdir -p "$stage"
  [[ "$ca" -ef "$stage/ca.crt" ]] || cp "$ca" "$stage/ca.crt"
  [[ "$gateway_cert" -ef "$stage/server-gateway.crt" ]] ||
    cp "$gateway_cert" "$stage/server-gateway.crt"

  say "checking the certificates"
  build_tools

  local ca_shown gateway_shown names
  ca_shown="$(tools pki show "$stage/ca.crt")" || die "cannot read $ca as a certificate"
  gateway_shown="$(tools pki show "$stage/server-gateway.crt")" ||
    die "cannot read $gateway_cert as a certificate"
  names="$(certificate_field "subject alternative names" "$gateway_shown")"
  printf 'CA: %s\n' "$(certificate_field subject "$ca_shown")"
  printf 'gateway certificate: issued by %s, names %s, valid until %s\n' \
    "$(certificate_field issuer "$gateway_shown")" "${names:-nothing}" \
    "$(certificate_field "not after" "$gateway_shown")"

  [[ "$(certificate_field "certificate authority" "$ca_shown")" == yes ]] ||
    die "$ca is not a certificate authority; pass the stand's out/pki/ca.crt"
  [[ "$(certificate_field issuer "$gateway_shown")" == "$(certificate_field subject "$ca_shown")" ]] ||
    die "$gateway_cert was not issued by $ca; take both files from the same stand"

  local each_name
  each_name="$(tr ',' '\n' <<<"$names" | sed 's/^ *//')"

  if ! grep -qixF -e "DNS:$host" -e "IP:$host" <<<"$each_name"; then
    die "the gateway certificate does not name $host (it names: ${names:-nothing}), so the \
terminal would refuse the gateway. On the stand delete out/pki/server-gateway.crt and .key, run \
'facepay-stand down' and 'facepay-stand up --host <every address>', copy the new certificate \
here and build again"
  fi

  local pin_output pin
  pin_output="$(tools pki pin "$stage/server-gateway.crt")" ||
    die "cannot compute the pin of $gateway_cert"
  pin="$(grep -m 1 '^sha256/' <<<"$pin_output")" || die "no pin in the output of 'pki pin'"

  if [[ -z "$pins" ]]; then
    pins="$pin"
  elif [[ ",$pins," != *",$pin,"* ]]; then
    die "--pin does not include the gateway certificate's pin $pin; the terminal would refuse \
the gateway"
  fi

  local entry
  local -a listed

  IFS=',' read -r -a listed <<<"$pins"

  for entry in "${listed[@]}"; do
    [[ "$entry" =~ ^sha256/[A-Za-z0-9+/]{43}=$ ]] || die "not a pin: $entry (sha256/<base64>)"
  done

  local url="https://$host:$GATEWAY_PORT/"

  [[ "$host" == *:* ]] && url="https://[$host]:$GATEWAY_PORT/"

  say "building the debug APK for $url"
  printf 'pins: %s\n' "$pins"
  windows_jvm_sockets

  (cd mobile-app && ./gradlew --console=plain assembleDebug \
    "-PbackendUrl=$url" \
    "-PcertificatePins=$pins" \
    "-PgatewayCaFile=$(native_path "$ROOT/$stage/ca.crt")") ||
    die "the Gradle build failed (see above); the terminal's model is fetched into \
models-storage/cache by 'python -I models-storage/fetch_models.py'"

  [[ -f "$DEBUG_APK" ]] || die "Gradle succeeded but $DEBUG_APK is missing"

  # Build results go to dist/ (git-ignored), next to what `cargo xtask dist` produces.
  local target="dist/stand/facepay-pos-${host//[^A-Za-z0-9.-]/_}-$(utc_stamp).apk"

  mkdir -p dist/stand
  cp "$DEBUG_APK" "$target"
  say "APK ready: $target"
  printf 'sha256: %s\n' "$(sha256sum "$target" | cut -d ' ' -f 1)"
  cat <<NEXT

Install it on the terminal:
  adb install -r $target

Then give the terminal its identity (docs/architecture/android.md). Copy
out/pki/terminal-<id>.p12 and out/pki/terminal-<id>.p12.password from the stand (never into git
or chat), then:
  adb push terminal-<id>.p12 /data/local/tmp/dev-terminal.p12
  adb push terminal-<id>.p12.password /data/local/tmp/dev-terminal.p12.password
  adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12 files/dev-terminal.p12
  adb shell run-as com.company.pos cp /data/local/tmp/dev-terminal.p12.password files/dev-terminal.p12.password
  adb shell rm /data/local/tmp/dev-terminal.p12 /data/local/tmp/dev-terminal.p12.password
  adb shell am force-stop com.company.pos

Start the app; 'cargo xtask android-logs' should show "dev terminal certificate imported into the
keystore", and settings -> terminal diagnostics -> check connection should reach the gateway.
Delete the local copies of the .p12 and its password afterwards.
NEXT
}

cmd_logs() {
  if [[ "${1:-}" != "--save" ]]; then
    compose --profile app logs --follow --tail 200 "$@"
    return
  fi

  shift
  [[ -f "$ENV_FILE" ]] || die "run up first"

  local target
  target="$LOG_DIR/compose-$(utc_stamp).log"
  say "writing the logs of the stand into $target"
  compose --profile app logs --timestamps --no-color "$@" >"$target"
  printf '%s lines in %s\n' "$(wc -l <"$target" | tr -d ' ')" "$target"
}

docker_versions() {
  if ! command -v docker >/dev/null; then
    printf 'docker: not installed\n'
    return
  fi

  local client server compose_version
  client="$(docker version --format '{{.Client.Version}}' 2>/dev/null || true)"
  server="$(docker version --format '{{.Server.Version}}' 2>/dev/null || true)"
  compose_version="$(docker compose version --short 2>/dev/null || true)"
  printf 'docker: client %s, server %s\n' "${client:-unknown}" "${server:-unreachable}"
  printf 'compose: %s\n' "${compose_version:-missing}"
}

# The script runs itself once more under tee, so the transcript holds both streams as they were
# shown, and the footer is written even when the run fails. tee ignores Ctrl+C, so stopping
# `logs` still closes the transcript. The script takes no secret arguments; they are logged as
# given.
run_with_transcript() {
  local name="${1:-help}"
  name="${name//[^A-Za-z0-9-]/_}"

  local log
  log="$LOG_DIR/$name-$(utc_stamp).log"
  [[ -e "$log" ]] && log="${log%.log}-$$.log"

  if ! mkdir -p "$LOG_DIR" 2>/dev/null || ! : >>"$log" 2>/dev/null; then
    die "cannot write $log; if out/logs belongs to root after an earlier run with sudo, run \
with sudo again or take it back: sudo chown -R \"\$(id -u):\$(id -g)\" out/logs"
  fi

  {
    printf 'facepay-stand %s\n' "$*"
    printf 'started: %s\n' "$(utc_now)"
    printf 'host: %s (%s)\n' "$(hostname 2>/dev/null || uname -n)" "$(uname -srm)"
    printf 'user: %s\n' "$(id -un 2>/dev/null || printf unknown)"
    printf 'commit: %s\n' "$(git describe --always --dirty 2>/dev/null || printf unknown)"
    docker_versions
    printf 'transcript: %s\n' "$log"
  } | tee -a "$log"

  local status

  trap ':' INT
  set +e
  FACEPAY_STAND_TRANSCRIPT="$log" "$BASH" "$SELF" "$@" 2>&1 | tee -i -a "$log"
  status="${PIPESTATUS[0]}"
  set -e
  trap - INT

  printf '\nfinished: %s, exit status %s\n' "$(utc_now)" "$status" | tee -a "$log"

  return "$status"
}

main() {
  local command="${1:-help}"
  shift || true

  case "$command" in
    up) cmd_up "$@" ;;
    terminal) cmd_terminal "$@" ;;
    admin) cmd_admin "$@" ;;
    apk) cmd_apk "$@" ;;
    models) cmd_models ;;
    revoke) cmd_revoke "$@" ;;
    mark) cmd_mark "$@" ;;
    calibrate) cmd_calibrate ;;
    log-level) cmd_log_level "$@" ;;
    log-terminal) cmd_log_terminal "$@" ;;
    status) compose --profile app ps ;;
    logs) cmd_logs "$@" ;;
    down) compose --profile app down ;;
    help | -h | --help) usage ;;
    *)
      usage
      exit 2
      ;;
  esac
}

# The first run writes the transcript and runs itself again inside it; that inner run does the
# command.
stand_entry() {
  if [[ -n "${FACEPAY_STAND_TRANSCRIPT:-}" ]]; then
    main "$@"
  else
    run_with_transcript "$@"
  fi
}
