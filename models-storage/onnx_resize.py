"""Rewrite the fixed input size of an ONNX detector without the `onnx` package.

The entry point is fetch_models.py: it builds every models.json entry that has "derivedFrom".
Only the protobuf fields that hold the shapes are rewritten; every other byte, the weights
included, is copied as it was, so the result is deterministic and the weights stay unchanged.
"""

from collections.abc import Callable

MODEL_GRAPH = 7
GRAPH_INPUT = 11
GRAPH_OUTPUT = 12
GRAPH_VALUE_INFO = 13
VALUE_INFO_TYPE = 2
TYPE_TENSOR = 1
TENSOR_SHAPE = 2
SHAPE_DIM = 1
DIM_VALUE = 1
VARINT = 0
FIXED64 = 1
LENGTH_DELIMITED = 2
FIXED32 = 5
INPUT_HEIGHT_INDEX = 2
INPUT_WIDTH_INDEX = 3
OUTPUT_CELLS_INDEX = 1


class Wire:
    """Reads and writes the protobuf wire format, one field at a time."""

    @staticmethod
    def read_varint(data: bytes, position: int) -> tuple[int, int]:
        value = 0
        shift = 0
        while True:
            byte = data[position]
            position += 1
            value |= (byte & 0x7F) << shift
            if not byte & 0x80:
                return value, position
            shift += 7

    @staticmethod
    def varint(value: int) -> bytes:
        out = bytearray()
        while True:
            byte = value & 0x7F
            value >>= 7
            if value:
                out.append(byte | 0x80)
            else:
                out.append(byte)
                return bytes(out)

    @classmethod
    def fields(cls, data: bytes):
        """Yields (field number, raw bytes of the whole field, payload) for each field."""
        position = 0
        while position < len(data):
            start = position
            tag, position = cls.read_varint(data, position)
            number, kind = tag >> 3, tag & 7
            if kind == VARINT:
                _, position = cls.read_varint(data, position)
                payload = data[start:position]
            elif kind == LENGTH_DELIMITED:
                size, position = cls.read_varint(data, position)
                payload = data[position : position + size]
                position += size
            elif kind == FIXED64:
                position += 8
                payload = data[start:position]
            elif kind == FIXED32:
                position += 4
                payload = data[start:position]
            else:
                raise ValueError(f"unsupported protobuf wire type {kind}")
            yield number, data[start:position], payload

    @classmethod
    def message(cls, number: int, payload: bytes) -> bytes:
        return cls.varint(number << 3 | LENGTH_DELIMITED) + cls.varint(len(payload)) + payload


class InputResizer:
    """Turns a fixed square detector input into another square size, shape metadata only."""

    def __init__(self, size: int) -> None:
        if size <= 0:
            raise ValueError("the input size must be positive")
        self.size = size

    def resize(self, model: bytes) -> bytes:
        return self.rewrite(model, MODEL_GRAPH, self.graph)

    def graph(self, graph: bytes) -> bytes:
        out = bytearray()
        for number, raw, payload in Wire.fields(graph):
            if number == GRAPH_VALUE_INFO:
                continue
            if number == GRAPH_INPUT:
                out += Wire.message(number, self.value_info(payload, self.input_dim))
            elif number == GRAPH_OUTPUT:
                out += Wire.message(number, self.value_info(payload, self.output_dim))
            else:
                out += raw
        return bytes(out)

    def value_info(self, info: bytes, dim: Callable[[int, bytes], bytes]) -> bytes:
        def shape(payload: bytes) -> bytes:
            index = 0
            out = bytearray()
            for number, raw, dimension in Wire.fields(payload):
                if number == SHAPE_DIM:
                    out += Wire.message(number, dim(index, dimension))
                    index += 1
                else:
                    out += raw
            return bytes(out)

        def tensor(payload: bytes) -> bytes:
            return self.rewrite(payload, TENSOR_SHAPE, shape)

        def kind(payload: bytes) -> bytes:
            return self.rewrite(payload, TYPE_TENSOR, tensor)

        return self.rewrite(info, VALUE_INFO_TYPE, kind)

    def input_dim(self, index: int, dimension: bytes) -> bytes:
        if index in (INPUT_HEIGHT_INDEX, INPUT_WIDTH_INDEX):
            return bytes([DIM_VALUE << 3 | VARINT]) + Wire.varint(self.size)
        return dimension

    def output_dim(self, index: int, dimension: bytes) -> bytes:
        return b"" if index == OUTPUT_CELLS_INDEX else dimension

    @staticmethod
    def rewrite(data: bytes, field: int, change: Callable[[bytes], bytes]) -> bytes:
        out = bytearray()
        for number, raw, payload in Wire.fields(data):
            out += Wire.message(number, change(payload)) if number == field else raw
        return bytes(out)
