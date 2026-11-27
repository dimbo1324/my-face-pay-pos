# OpenBao banking-perimeter bootstrap library (invoked via ../bootstrap-openbao).
set -eu

# Idempotent bootstrap for OpenBao in the FacePay banking perimeter:
#   1. Three isolated PKI mounts (service, terminal, admin) with CRL/OCSP URLs
#   2. Transit engine with application PII encryption, audit anchor HMAC, and
#      ISO/IEC 24745 biometric template protection keys
#   3. Dynamic short-lived PostgreSQL credentials engine
#
# Requires BAO_ADDR, BAO_CACERT, and BAO_TOKEN in the caller's environment.

: "${BAO_ADDR:?set BAO_ADDR (e.g. https://127.0.0.1:8200)}"
: "${BAO_TOKEN:?set BAO_TOKEN}"

PKI_BASE_URL="${FACEPAY_PKI_BASE_URL:-https://pki.facepay.internal:8200}"
PG_CONN_URL="${FACEPAY_OPENBAO_PG_URL:-postgresql://{{username}}:{{password}}@postgres:5432/facepay?sslmode=verify-full}"
PG_ADMIN_USER="${FACEPAY_OPENBAO_PG_ADMIN:-facepay_migrator}"

enable_mount() {
  mount_path="$1"
  engine_type="$2"
  max_ttl="$3"
  if ! bao secrets list -format=json | grep -q "\"${mount_path}/\""; then
    bao secrets enable -path="${mount_path}" -max-lease-ttl="${max_ttl}" "${engine_type}"
  fi
}

setup_pki() {
  mount_path="$1"
  common_name="$2"
  max_ttl="$3"
  role_name="$4"
  role_ttl="$5"
  allowed_domains="$6"

  enable_mount "${mount_path}" pki "${max_ttl}"

  if ! bao read "${mount_path}/cert/ca" >/dev/null 2>&1; then
    bao write "${mount_path}/root/generate/internal" \
      common_name="${common_name}" \
      ttl="${max_ttl}" \
      key_type="ec" \
      key_bits=256 >/dev/null
  fi

  bao write "${mount_path}/config/urls" \
    issuing_certificates="${PKI_BASE_URL}/v1/${mount_path}/ca" \
    crl_distribution_points="${PKI_BASE_URL}/v1/${mount_path}/crl" \
    ocsp_servers="${PKI_BASE_URL}/v1/${mount_path}/ocsp" >/dev/null

  bao write "${mount_path}/roles/${role_name}" \
    allowed_domains="${allowed_domains}" \
    allow_subdomains=true \
    key_type="ec" \
    key_bits=256 \
    max_ttl="${role_ttl}" \
    ttl="${role_ttl}" >/dev/null
}

setup_pki "pki_service" "FacePay Internal Service CA" "87600h" "service" "24h" "facepay.internal,svc.local"
setup_pki "pki_terminal" "FacePay POS Terminal CA" "87600h" "terminal" "720h" "terminals.facepay.internal"
setup_pki "pki_admin" "FacePay Operator Admin CA" "87600h" "operator" "168h" "admin.facepay.internal"

enable_mount "transit" transit "87600h"

bao write -f transit/keys/facepay-pii type=aes256-gcm96 derived=true convergent_encryption=true >/dev/null
bao write -f transit/keys/facepay-audit-anchor type=aes256-gcm96 >/dev/null
bao write -f transit/keys/facepay-template-protect type=aes256-gcm96 derived=true >/dev/null

if [ -n "${FACEPAY_OPENBAO_PG_PASSWORD:-}" ]; then
  enable_mount "database" database "24h"

  bao write database/config/facepay-postgres \
    plugin_name=postgresql-database-plugin \
    allowed_roles="gateway,identity,audit,payments" \
    connection_url="${PG_CONN_URL}" \
    username="${PG_ADMIN_USER}" \
    password="${FACEPAY_OPENBAO_PG_PASSWORD}" >/dev/null

  for role_pair in \
    "gateway:facepay_gateway" \
    "identity:facepay_identity" \
    "audit:facepay_audit" \
    "payments:facepay_payments"
  do
    role_name="${role_pair%%:*}"
    pg_parent="${role_pair##*:}"
    bao write "database/roles/${role_name}" \
      db_name=facepay-postgres \
      creation_statements="CREATE ROLE \"{{name}}\" WITH LOGIN PASSWORD '{{password}}' VALID UNTIL '{{expiration}}' IN ROLE ${pg_parent};" \
      revocation_statements="REASSIGN OWNED BY \"{{name}}\" TO ${pg_parent}; DROP OWNED BY \"{{name}}\"; DROP ROLE IF EXISTS \"{{name}}\";" \
      default_ttl="1h" \
      max_ttl="4h" >/dev/null
  done
fi

echo "OpenBao bootstrap completed."
