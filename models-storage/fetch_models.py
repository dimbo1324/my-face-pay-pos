"""Download registered model files into models-storage/cache and verify their SHA-256.

Run as: python -I models-storage/fetch_models.py [name ...]

Names, URLs and SHA-256 checksums come from models.json, which the Android build reads too.
"""

import hashlib
import json
import sys
import urllib.request
from pathlib import Path

CACHE = Path(__file__).resolve().parent / "cache"

REGISTRY = Path(__file__).resolve().parent / "models.json"


def load_models() -> dict[str, tuple[str, str]]:
    entries = json.loads(REGISTRY.read_text(encoding="utf-8"))["models"]
    return {name: (entry["url"], entry["sha256"]) for name, entry in entries.items()}


def sha256_of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def fetch(name: str, url: str, expected: str) -> bool:
    target = CACHE / name
    if target.exists() and sha256_of(target) == expected:
        print(f"ok      {name}")
        return True
    CACHE.mkdir(parents=True, exist_ok=True)
    urllib.request.urlretrieve(url, target)
    actual = sha256_of(target)
    if actual != expected:
        target.unlink()
        print(f"BAD     {name}: expected {expected}, got {actual}; file removed")
        return False
    print(f"fetched {name}")
    return True


def main() -> int:
    models = load_models()
    wanted = sys.argv[1:] or list(models)
    results = [fetch(name, *models[name]) for name in wanted]
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
