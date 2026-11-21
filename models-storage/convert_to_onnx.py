"""Convert registered PyTorch weights to ONNX and verify every output against the register.

Run as: out/venv-models/Scripts/python -I models-storage/convert_to_onnx.py [--record]
(on Linux: out/venv-models/bin/python). The interpreter needs the exact packages of
models-storage/requirements-convert.txt: another PyTorch may write different bytes.

For each entry of "conversions" in models.json the script fetches the source weights through
fetch_models.py (SHA-256 checked), loads them as plain tensors (`weights_only`, so a weights
file cannot run code), builds the network from the reviewed copy in minifasnet/architecture.py,
exports ONNX into models-storage/cache/ and checks the file's SHA-256 against the register.
It also runs the network on a fixed synthetic input and checks the logits against
services/biometric-worker/tests/fixtures/minifasnet_reference.json, which the worker's tests
compare with their own inference of the ONNX file.

--record writes the SHA-256 and the reference logits instead of checking them; use it only
when a conversion changes on purpose, and commit both files together.
"""

import importlib.util
import json
import sys
from pathlib import Path

import torch

HERE = Path(__file__).resolve().parent
REGISTRY = HERE / "models.json"
REFERENCE = HERE.parent / "services/biometric-worker/tests/fixtures/minifasnet_reference.json"
TOLERANCE = 1e-4


def load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


fetch_models = load_module("fetch_models", HERE / "fetch_models.py")
architecture = load_module("architecture", HERE / "minifasnet" / "architecture.py")


def probe_input(height: int, width: int) -> torch.Tensor:
    """A fixed 1x3xHxW input in the model's own range (0..255); the worker's tests build the
    same one: value = (channel * 97 + y * 13 + x * 7) mod 256."""
    channel = torch.arange(3).view(3, 1, 1)
    row = torch.arange(height).view(1, height, 1)
    column = torch.arange(width).view(1, 1, width)
    return ((channel * 97 + row * 13 + column * 7) % 256).float().unsqueeze(0)


def build(entry: dict) -> torch.nn.Module:
    height, width = entry["input"]
    kernel = ((height + 15) // 16, (width + 15) // 16)
    network = architecture.ARCHITECTURES[entry["architecture"]](kernel)
    state = torch.load(fetch_models.CACHE / entry["source"], map_location="cpu", weights_only=True)
    state = {key.removeprefix("module."): value for key, value in state.items()}
    network.load_state_dict(state, strict=True)
    return network.eval()


def convert(name: str, entry: dict, record: bool, references: dict) -> bool:
    models = fetch_models.load_models()
    if not fetch_models.fetch(entry["source"], *models[entry["source"]]):
        return False

    network = build(entry)
    height, width = entry["input"]
    probe = probe_input(height, width)
    target = fetch_models.CACHE / name

    with torch.no_grad():
        logits = network(probe)[0].tolist()
        torch.onnx.export(
            network,
            (probe,),
            str(target),
            input_names=["input"],
            output_names=["logits"],
            opset_version=13,
            do_constant_folding=True,
            dynamo=False,
        )

    actual = fetch_models.sha256_of(target)
    if record:
        entry["sha256"] = actual
        references[name] = logits
        print(f"recorded {name}: {actual}")
        return True

    expected_logits = references.get(name)
    if (
        expected_logits is None
        or len(expected_logits) != len(logits)
        or any(abs(a - b) > TOLERANCE for a, b in zip(logits, expected_logits))
    ):
        target.unlink()
        print(f"BAD     {name}: logits {logits} differ from the reference {expected_logits}; file removed")
        return False

    if actual != entry["sha256"]:
        target.unlink()
        print(f"BAD     {name}: expected {entry['sha256']}, got {actual}; file removed")
        return False

    print(f"ok      {name}")
    return True


def main() -> int:
    record = "--record" in sys.argv[1:]
    registry = json.loads(REGISTRY.read_text(encoding="utf-8"))
    references = json.loads(REFERENCE.read_text(encoding="utf-8")) if REFERENCE.exists() else {}
    results = [
        convert(name, entry, record, references) for name, entry in registry.get("conversions", {}).items()
    ]

    if record:
        REGISTRY.write_text(json.dumps(registry, indent=2) + "\n", encoding="utf-8", newline="\n")
        REFERENCE.parent.mkdir(parents=True, exist_ok=True)
        REFERENCE.write_text(json.dumps(references, indent=2) + "\n", encoding="utf-8", newline="\n")

    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
