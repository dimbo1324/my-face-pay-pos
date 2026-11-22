# -----------
# entry point
# -----------
"""Synthesises the POS UI sounds in app/src/main/res/raw as 16-bit mono WAV (stdlib only).

Usage: python tools/make_sounds.py app/src/main/res/raw
The synthesis is in sounds.py, loaded by path like the other tool entry points.
"""

import importlib.util
import sys
from pathlib import Path


def main() -> int:
    path = Path(__file__).resolve().with_name("sounds.py")
    spec = importlib.util.spec_from_file_location("sounds", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.write_all(sys.argv[1]) or 0


if __name__ == "__main__":
    sys.exit(main())
