"""Download registered model files into models-storage/cache and verify their SHA-256.

Run as: python -I models-storage/fetch_models.py [name ...]

Names, URLs and SHA-256 checksums come from models.json, which the Android build reads too.
"""

import hashlib
import json
import os
import shutil
import sys
import urllib.request
from pathlib import Path

CACHE = Path(__file__).resolve().parent / "cache"

REGISTRY = Path(__file__).resolve().parent / "models.json"

TIMEOUT_SECONDS = 60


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
    # Downloaded beside the target and renamed only once verified, so an interrupted or
    # concurrent run never leaves a partial file under the name the consumers load. The
    # suffix keeps the extension, which .gitignore covers.
    partial = target.with_suffix(f".partial-{os.getpid()}{target.suffix}")
    try:
        with (
            urllib.request.urlopen(url, timeout=TIMEOUT_SECONDS) as response,
            partial.open("wb") as handle,
        ):
            shutil.copyfileobj(response, handle, 1 << 20)
        actual = sha256_of(partial)
        if actual != expected:
            print(f"BAD     {name}: expected {expected}, got {actual}; file removed")
            return False
        partial.replace(target)
    except OSError as error:
        print(f"FAILED  {name}: {error}")
        return False
    finally:
        partial.unlink(missing_ok=True)
    print(f"fetched {name}")
    return True


def main() -> int:
    models = load_models()
    wanted = sys.argv[1:] or list(models)
    unknown = [name for name in wanted if name not in models]
    if unknown:
        print(f"unknown model(s): {', '.join(unknown)}; registered: {', '.join(models)}")
        return 1
    results = [fetch(name, *models[name]) for name in wanted]
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
