ui            = false
disable_mlock = true

storage "file" {
  path = "/openbao/file"
}

listener "tcp" {
  address            = "0.0.0.0:8200"
  tls_cert_file      = "/etc/openbao/pki/server.crt"
  tls_key_file       = "/etc/openbao/pki/server.key"
  tls_client_ca_file = "/etc/openbao/pki/ca.crt"
  tls_min_version    = "tls13"
}

telemetry {
  prometheus_retention_time = "30m"
  disable_hostname          = true
}

# Banking HSM auto-unseal (PKCS#11): enable in production bank perimeter by supplying
# the vendor's PKCS#11 library, slot, PIN (via env BAO_HSM_PIN) and key labels.
#
# seal "pkcs11" {
#   lib            = "/usr/lib/softhsm/libsofthsm2.so"
#   slot           = "0"
#   key_label      = "facepay-unseal-key"
#   hmac_key_label = "facepay-hmac-key"
#   generate_key   = "true"
# }
