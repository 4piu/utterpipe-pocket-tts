#!/usr/bin/env python3
"""Reproduce the rejected selective-INT8 ONNX exporter for regression tests."""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import stat
import tempfile


ORIGINAL_SHA256 = "a395b3427c555ccef260dba924ee1383f7d0890f93576985c772d5585723dc56"
PATCHED_SHA256 = "f34e4db09f0f4e676ecb96f08f535610b90819195aa209265a65ca3e698861ce"

BEFORE = '''def quantize_model(onnx_dir: Path, src_name: str, dst_name: str):
    """Apply dynamic INT8 quantization to an ONNX model."""
    from onnxruntime.quantization import quantize_dynamic, QuantType

    src_path = onnx_dir / src_name
    dst_path = onnx_dir / dst_name
    assert src_path.exists(), f"Source model not found: {src_path}"

    quantize_dynamic(
        model_input=str(src_path),
        model_output=str(dst_path),
        weight_type=QuantType.QInt8,
        op_types_to_quantize=["MatMul"],
    )

    src_mb = src_path.stat().st_size / 1e6
    dst_mb = dst_path.stat().st_size / 1e6
    print(f"  ✓ {src_name} → {dst_name} ({dst_mb:.1f} MB, {dst_mb/src_mb*100:.0f}%)")


def run_quantization(onnx_dir: Path):
    """Quantize all target models to INT8."""
    print(f"\\nINT8 Quantization")
    print("-" * 40)
    for name, src in QUANT_TARGETS.items():
        dst = src.replace(".onnx", "_int8.onnx")
        quantize_model(onnx_dir, src, dst)
'''

AFTER = '''def _flow_lm_main_int8_nodes(src_path: Path) -> list[str]:
    """Select only backbone projections that passed the acoustic gate."""
    import onnx

    model = onnx.load(str(src_path), load_external_data=False)
    initializer_names = {initializer.name for initializer in model.graph.initializer}
    weight_matmuls = [
        node.name
        for node in model.graph.node
        if node.op_type == "MatMul"
        and len(node.input) >= 2
        and node.input[1] in initializer_names
    ]

    def layer_node(stem: str, layer: int) -> str:
        suffix = "" if layer == 0 else f"_{layer}"
        return f"/{stem}{suffix}/MatMul"

    expected = ["/input_linear/MatMul"]
    selected = ["/input_linear/MatMul"]
    for layer in range(6):
        attention_in = layer_node("in_proj", layer)
        attention_out = layer_node("out_proj", layer)
        expansion = layer_node("linear1", layer)
        contraction = layer_node("linear2", layer)
        expected.extend((attention_in, attention_out, expansion, contraction))
        selected.extend((attention_in, attention_out, expansion))

    if len(weight_matmuls) != len(set(weight_matmuls)) or set(weight_matmuls) != set(expected):
        raise RuntimeError("flow_lm_main projection graph does not match the reviewed layout")
    if len(selected) != 19:
        raise RuntimeError("flow_lm_main selective INT8 node count is unexpected")
    return selected


def quantize_model(
    onnx_dir: Path,
    src_name: str,
    dst_name: str,
    nodes_to_quantize: list[str] | None = None,
):
    """Apply reviewed dynamic INT8 quantization to an ONNX model."""
    import onnx
    from onnxruntime.quantization import quantize_dynamic, QuantType

    src_path = onnx_dir / src_name
    dst_path = onnx_dir / dst_name
    assert src_path.exists(), f"Source model not found: {src_path}"

    quantize_dynamic(
        model_input=str(src_path),
        model_output=str(dst_path),
        weight_type=QuantType.QInt8,
        op_types_to_quantize=["MatMul"],
        nodes_to_quantize=nodes_to_quantize,
    )

    if nodes_to_quantize is not None:
        quantized = onnx.load(str(dst_path), load_external_data=False)
        quantized_count = sum(node.op_type == "MatMulInteger" for node in quantized.graph.node)
        if quantized_count != len(nodes_to_quantize):
            raise RuntimeError("flow_lm_main selective INT8 output count is unexpected")

    src_mb = src_path.stat().st_size / 1e6
    dst_mb = dst_path.stat().st_size / 1e6
    policy = " selective" if nodes_to_quantize is not None else ""
    print(
        f"  ✓ {src_name} → {dst_name} "
        f"({dst_mb:.1f} MB, {dst_mb/src_mb*100:.0f}%,{policy} INT8)"
    )


def run_quantization(onnx_dir: Path):
    """Quantize the reviewed projection sets for all target models."""
    print(f"\\nINT8 Quantization")
    print("-" * 40)
    for name, src in QUANT_TARGETS.items():
        dst = src.replace(".onnx", "_int8.onnx")
        src_path = onnx_dir / src
        nodes = _flow_lm_main_int8_nodes(src_path) if name == "flow_lm_main" else None
        quantize_model(onnx_dir, src, dst, nodes)
'''


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def patched_bytes(original: bytes) -> bytes:
    if digest(original) != ORIGINAL_SHA256:
        raise SystemExit("PocketTTS.cpp exporter does not match the pinned original")
    text = original.decode("utf-8")
    if text.count(BEFORE) != 1:
        raise SystemExit("PocketTTS.cpp exporter replacement is not unique")
    return text.replace(BEFORE, AFTER, 1).encode("utf-8")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    args = parser.parse_args()

    source = args.source.resolve(strict=True)
    source_mode = stat.S_IMODE(source.stat().st_mode)
    patched = patched_bytes(source.read_bytes())
    if digest(patched) != PATCHED_SHA256:
        raise SystemExit("PocketTTS.cpp patched exporter digest is unexpected")

    descriptor, temporary = tempfile.mkstemp(prefix=".export_onnx.py.", dir=source.parent)
    try:
        with os.fdopen(descriptor, "wb") as output:
            os.fchmod(output.fileno(), source_mode)
            output.write(patched)
            output.flush()
            os.fsync(output.fileno())
        os.replace(temporary, source)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


if __name__ == "__main__":
    main()
