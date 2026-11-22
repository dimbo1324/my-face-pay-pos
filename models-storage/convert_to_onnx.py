# -----------
# entry point
# -----------
"""Convert registered PyTorch weights to ONNX and verify every output against the register.

Run as: out/venv-models/Scripts/python -I models-storage/convert_to_onnx.py [--record]
(on Linux: out/venv-models/bin/python). What it does and when to use --record:
onnx_conversion.py, loaded by path because `-I` keeps this folder off `sys.path`.
"""

import importlib.util
import sys
from pathlib import Path


def main() -> int:
    path = Path(__file__).resolve().with_name("onnx_conversion.py")
    spec = importlib.util.spec_from_file_location("onnx_conversion", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.main(sys.argv[1:])


if __name__ == "__main__":
    sys.exit(main())
