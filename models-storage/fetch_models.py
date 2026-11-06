"""Download registered model files into models-storage/cache and verify their SHA-256.

Run as: python -I models-storage/fetch_models.py [name ...]
"""

import hashlib
import sys
import urllib.request
from pathlib import Path

CACHE = Path(__file__).resolve().parent / "cache"

MODELS = {
    "face_detection_yunet_2023mar.onnx": (
        "https://github.com/opencv/opencv_zoo/raw/main/models/face_detection_yunet/"
        "face_detection_yunet_2023mar.onnx",
        "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4",
    ),
    "face_recognition_sface_2021dec.onnx": (
        "https://github.com/opencv/opencv_zoo/raw/main/models/face_recognition_sface/"
        "face_recognition_sface_2021dec.onnx",
        "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
    ),
}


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
    wanted = sys.argv[1:] or list(MODELS)
    results = [fetch(name, *MODELS[name]) for name in wanted]
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
