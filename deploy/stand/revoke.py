# -----------
# entry point
# -----------
"""Erase one person's biometric data through the gateway, as the terminal that enrolled them.

Run by `facepay-stand revoke` inside a Python container on the stand's network:
python -I /stand/revoke.py --ca ... --cert ... --key ... <user id>. Exit status: 0 erased, 1
refused or failed, 2 bad arguments. The work is in revoke_client.py.
"""

import importlib.util
import sys
from pathlib import Path


def main() -> int:
    path = Path(__file__).resolve().with_name("revoke_client.py")
    spec = importlib.util.spec_from_file_location("revoke_client", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.run(module.parser().parse_args())


if __name__ == "__main__":
    sys.exit(main())
