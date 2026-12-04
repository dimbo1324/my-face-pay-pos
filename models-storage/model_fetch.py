"""Download registered model files into models-storage/cache and verify their SHA-256.

The entry point is fetch_models.py: python -I models-storage/fetch_models.py [name ...]

Names, URLs and SHA-256 checksums come from models.json, which the Android build reads too.
"""

import hashlib
import importlib.util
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
    return {name: (entry["url"], entry["sha256"]) for name, entry in entries.items() if "url" in entry}


def load_derived() -> dict[str, tuple[str, int, str]]:
    """Files built from another registered file: name -> (source name, input size, SHA-256)."""
    entries = json.loads(REGISTRY.read_text(encoding="utf-8"))["models"]
    return {
        name: (entry["derivedFrom"], entry["inputSize"], entry["sha256"])
        for name, entry in entries.items()
        if "derivedFrom" in entry
    }


def derive(name: str, source: str, size: int, expected: str) -> bool:
    target = CACHE / name
    if target.exists() and sha256_of(target) == expected:
        print(f"ok      {name}")
        return True
    models = load_models()
    if not fetch(source, *models[source]):
        return False
    resizer = load_resizer()
    data = resizer.InputResizer(size).resize((CACHE / source).read_bytes())
    actual = hashlib.sha256(data).hexdigest()
    if actual != expected:
        print(f"BAD     {name}: expected {expected}, got {actual}; file not written")
        return False
    partial = target.with_suffix(f".partial-{os.getpid()}{target.suffix}")
    try:
        partial.write_bytes(data)
        partial.replace(target)
    except OSError as error:
        print(f"FAILED  {name}: {error}")
        return False
    finally:
        partial.unlink(missing_ok=True)
    print(f"derived {name} from {source}")
    return True


def load_resizer():
    path = Path(__file__).resolve().with_name("onnx_resize.py")
    spec = importlib.util.spec_from_file_location("onnx_resize", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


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


def main(arguments: list[str]) -> int:
    models = load_models()
    derived = load_derived()
    wanted = arguments or [*models, *derived]
    unknown = [name for name in wanted if name not in models and name not in derived]
    if unknown:
        print(f"unknown model(s): {', '.join(unknown)}; registered: {', '.join([*models, *derived])}")
        return 1
    results = [
        derive(name, *derived[name]) if name in derived else fetch(name, *models[name]) for name in wanted
    ]
    return 0 if all(results) else 1
