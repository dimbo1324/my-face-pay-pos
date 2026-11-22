"""Erase one person's biometric data through the gateway, as the terminal that enrolled them.

The entry point is revoke.py; this module holds the work and is what the tests import.

Run by `facepay-stand revoke` inside a Python container on the stand's network. It makes the call
a terminal makes (`DELETE /api/v1/users/{userId}` over mutual TLS with a request id, a nonce and
a timestamp), so the erasure runs through the gateway's own flow: templates removed from the
vector store and the database, the audit event written. Nothing here touches a database.

Exit status: 0 erased, 1 refused or failed, 2 bad arguments.
"""

import argparse
import base64
import http.client
import json
import os
import ssl
import sys
import time
import uuid
from datetime import datetime, timezone

RETRYABLE = {503}
ATTEMPTS = 3
PAUSE_SECONDS = 2.0
TIMEOUT_SECONDS = 20.0

REASONS = {
    400: "the gateway did not understand the request",
    401: "the gateway does not know this terminal certificate; was it registered with `terminal`?",
    403: "this terminal may not erase this person: it needs the enrollment permission and must "
    "be the terminal that enrolled the person",
    409: "the nonce was already used (a retry collided); run the command again",
    429: "the gateway's rate limit is reached; wait a minute and run the command again",
    503: "the gateway could not finish (a service or the audit trail is unavailable)",
}


def nonce():
    """A single-use value of 24 random bytes, base64url without padding (32 characters)."""
    return base64.urlsafe_b64encode(os.urandom(24)).rstrip(b"=").decode("ascii")


def timestamp(now=None):
    """The terminal clock the gateway checks, RFC 3339 UTC to the second."""
    moment = now or datetime.now(timezone.utc)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def headers(request_id, now=None):
    """The headers of one erase call; a fresh nonce for every attempt."""
    return {
        "X-Request-Id": request_id,
        "X-Nonce": nonce(),
        "X-Timestamp": timestamp(now),
    }


def check_user_id(value):
    """The user id as the gateway wants it: a UUID in its canonical lower-case form."""
    parsed = uuid.UUID(value)
    return str(parsed)


def explain(status):
    return REASONS.get(status, f"unexpected answer {status}")


def tls_context(ca_file, cert_file, key_file):
    context = ssl.create_default_context(cafile=ca_file)
    context.load_cert_chain(certfile=cert_file, keyfile=key_file)
    return context


def erase(host, port, context, user_id, request_id):
    """One attempt. Returns (status, body text)."""
    connection = http.client.HTTPSConnection(host, port, context=context, timeout=TIMEOUT_SECONDS)

    try:
        connection.request("DELETE", f"/api/v1/users/{user_id}", headers=headers(request_id))
        response = connection.getresponse()
        body = response.read().decode("utf-8", "replace")

        return response.status, body
    finally:
        connection.close()


def problem_code(body):
    """The machine-readable code of a problem+json answer, when there is one."""
    try:
        document = json.loads(body)
    except ValueError:
        return ""

    if isinstance(document, dict):
        return str(document.get("code") or document.get("type") or "")[:80]

    return ""


def run(arguments):
    try:
        user_id = check_user_id(arguments.user_id)
    except ValueError:
        print(f"revoke: `{arguments.user_id}` is not a user id", file=sys.stderr)

        return 2

    context = tls_context(arguments.ca, arguments.cert, arguments.key)
    request_id = str(uuid.uuid4())
    status = 0

    for attempt in range(1, ATTEMPTS + 1):
        try:
            status, body = erase(arguments.host, arguments.port, context, user_id, request_id)
        except (OSError, ssl.SSLError, http.client.HTTPException) as error:
            print(f"revoke: attempt {attempt}: {error}", file=sys.stderr)
            status, body = 0, ""
        else:
            code = problem_code(body)
            print(
                f"revoke: attempt {attempt}: HTTP {status}"
                + (f" ({code})" if code else "")
                + f", request {request_id}"
            )

        if status == 204:
            print("revoke: erased: the gateway confirmed that the person no longer exists")

            return 0

        if status not in RETRYABLE and status != 0:
            break

        time.sleep(PAUSE_SECONDS)

    print(f"revoke: failed: {explain(status) if status else 'the gateway is not reachable'}",
          file=sys.stderr)

    return 1


def parser():
    result = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    result.add_argument("--host", default="gateway")
    result.add_argument("--port", type=int, default=8443)
    result.add_argument("--ca", required=True)
    result.add_argument("--cert", required=True)
    result.add_argument("--key", required=True)
    result.add_argument("user_id")

    return result

