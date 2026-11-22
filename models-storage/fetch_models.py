# -----------
# entry point
# -----------
"""Download registered model files into models-storage/cache and verify their SHA-256.

Run as: python -I models-storage/fetch_models.py [name ...]

Names, URLs and SHA-256 checksums come from models.json, which the Android build reads too.
The work is in model_fetch.py, loaded by path because `-I` keeps this folder off `sys.path`.
"""

import importlib.util
import sys
from pathlib import Path


def main() -> int:
    path = Path(__file__).resolve().with_name("model_fetch.py")
    spec = importlib.util.spec_from_file_location("model_fetch", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.main(sys.argv[1:])


if __name__ == "__main__":
    sys.exit(main())
