# SPIRE workload registration library (invoked via ../register-workloads).
set -eu

# Registers SPIFFE workload identities for all FacePay backend microservices.
# Run inside the spire-server container after the spire-agent has attested.

PARENT_ID="${FACEPAY_SPIRE_PARENT_ID:-spiffe://facepay.internal/agent/docker-host}"
SOCKET="${FACEPAY_SPIRE_SOCKET:-/tmp/spire-server/private/api.sock}"

for service in gateway identity-service biometric-worker audit-service payment-adapter; do
  if output=$(spire-server entry create \
    -socketPath "${SOCKET}" \
    -parentID "${PARENT_ID}" \
    -spiffeID "spiffe://facepay.internal/service/${service}" \
    -selector "docker:label:com.docker.compose.service:${service}" \
    -x509SVIDTTL 3600 \
    -dns "${service}" 2>&1); then
    echo "registered ${service}"
  elif printf '%s' "${output}" | grep -qi "already exists"; then
    echo "already registered ${service}"
  else
    printf '%s\n' "${output}" >&2
    echo "SPIRE registration of ${service} failed" >&2
    exit 1
  fi
done

echo "SPIRE workload entries registered."
