"""Tests of onnx_resize.py: python -I -B -m unittest discover -s models-storage -p "test_*.py"."""

import importlib.util
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("onnx_resize", Path(__file__).resolve().with_name("onnx_resize.py"))
onnx_resize = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(onnx_resize)

Wire = onnx_resize.Wire


class ModelBuilder:
    """Builds the few protobuf messages the resizer reads: a graph with one input and one output."""

    @staticmethod
    def dimension(value: int | None) -> bytes:
        return Wire.message(1, b"" if value is None else bytes([0x08]) + Wire.varint(value))

    @classmethod
    def value_info(cls, name: bytes, dims: list[int]) -> bytes:
        shape = b"".join(cls.dimension(value) for value in dims)
        tensor = bytes([0x08, 1]) + Wire.message(2, shape)
        return Wire.message(1, name) + Wire.message(2, Wire.message(1, tensor))

    @classmethod
    def model(cls, weights: bytes) -> bytes:
        graph = (
            Wire.message(1, b"node")
            + Wire.message(5, weights)
            + Wire.message(11, cls.value_info(b"input", [1, 3, 640, 640]))
            + Wire.message(12, cls.value_info(b"cls_8", [1, 6400, 1]))
            + Wire.message(13, cls.value_info(b"hidden", [1, 8, 640, 640]))
        )
        return bytes([0x08, 6]) + Wire.message(7, graph)


def dims_of(model: bytes, field: int) -> list[int | None]:
    graph = next(payload for number, _, payload in Wire.fields(model) if number == 7)
    info = next(payload for number, _, payload in Wire.fields(graph) if number == field)
    type_proto = next(payload for number, _, payload in Wire.fields(info) if number == 2)
    tensor = next(payload for number, _, payload in Wire.fields(type_proto) if number == 1)
    shape = next(payload for number, _, payload in Wire.fields(tensor) if number == 2)
    values = []
    for _, _, dimension in Wire.fields(shape):
        fields = list(Wire.fields(dimension))
        values.append(Wire.read_varint(fields[0][2], 1)[0] if fields else None)
    return values


class InputResizerTest(unittest.TestCase):
    def test_input_height_and_width_change_and_batch_and_channels_stay(self):
        resized = onnx_resize.InputResizer(320).resize(ModelBuilder.model(b"w"))

        self.assertEqual([1, 3, 320, 320], dims_of(resized, 11))

    def test_output_cell_dimension_is_cleared(self):
        resized = onnx_resize.InputResizer(320).resize(ModelBuilder.model(b"w"))

        self.assertEqual([1, None, 1], dims_of(resized, 12))

    def test_value_info_is_dropped_and_other_fields_are_copied_unchanged(self):
        weights = bytes(range(256)) * 4
        resized = onnx_resize.InputResizer(320).resize(ModelBuilder.model(weights))
        graph = next(payload for number, _, payload in Wire.fields(resized) if number == 7)
        numbers = [number for number, _, _ in Wire.fields(graph)]

        self.assertNotIn(13, numbers)
        self.assertIn(Wire.message(5, weights), graph)

    def test_result_is_deterministic(self):
        model = ModelBuilder.model(b"w")

        self.assertEqual(onnx_resize.InputResizer(320).resize(model), onnx_resize.InputResizer(320).resize(model))

    def test_same_size_keeps_the_input(self):
        resized = onnx_resize.InputResizer(640).resize(ModelBuilder.model(b"w"))

        self.assertEqual([1, 3, 640, 640], dims_of(resized, 11))

    def test_non_positive_size_is_refused(self):
        with self.assertRaises(ValueError):
            onnx_resize.InputResizer(0)

    def test_varint_round_trip_over_several_bytes(self):
        for value in (0, 1, 127, 128, 300, 1 << 20):
            self.assertEqual((value, len(Wire.varint(value))), Wire.read_varint(Wire.varint(value), 0))


if __name__ == "__main__":
    unittest.main()
