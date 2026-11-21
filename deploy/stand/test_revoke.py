"""Checks of deploy/stand/revoke.py that need no gateway: cd deploy/stand && python -m unittest -v test_revoke"""

import re
import unittest
import uuid
from datetime import datetime, timezone

import revoke


class HeaderTests(unittest.TestCase):
    def test_nonce_meets_the_contract(self):
        for _ in range(50):
            value = revoke.nonce()

            self.assertTrue(re.fullmatch(r"[A-Za-z0-9_-]{22,64}", value), value)

    def test_nonces_are_never_repeated(self):
        self.assertEqual(len({revoke.nonce() for _ in range(200)}), 200)

    def test_timestamp_is_rfc3339_utc_to_the_second(self):
        moment = datetime(2026, 11, 21, 20, 30, 5, 999999, tzinfo=timezone.utc)

        self.assertEqual(revoke.timestamp(moment), "2026-11-21T20:30:05Z")

    def test_headers_carry_the_request_id_and_a_fresh_nonce(self):
        request_id = str(uuid.uuid4())
        first = revoke.headers(request_id)
        second = revoke.headers(request_id)

        self.assertEqual(first["X-Request-Id"], request_id)
        self.assertNotEqual(first["X-Nonce"], second["X-Nonce"])


class ArgumentTests(unittest.TestCase):
    def test_a_user_id_is_normalised(self):
        value = "0A1B2C3D-0000-4000-8000-000000000001"

        self.assertEqual(revoke.check_user_id(value), value.lower())

    def test_a_non_uuid_is_refused(self):
        for wrong in ["", "pos-1", "1234", "../etc/passwd", "g" * 36]:
            with self.assertRaises(ValueError):
                revoke.check_user_id(wrong)

    def test_problem_codes_are_read_defensively(self):
        self.assertEqual(revoke.problem_code('{"code": "terminal_forbidden"}'), "terminal_forbidden")
        self.assertEqual(revoke.problem_code("not json"), "")
        self.assertEqual(revoke.problem_code("[1]"), "")

    def test_every_refusal_has_an_explanation(self):
        for status in (400, 401, 403, 409, 429, 503):
            self.assertTrue(revoke.explain(status))

        self.assertIn("999", revoke.explain(999))


if __name__ == "__main__":
    unittest.main()
