#!/usr/bin/env python3
"""Apply the one reviewed PocketTTS.cpp evaluation-source change."""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import stat
import tempfile


ORIGINAL_SHA256 = "c9a844bd66c85d1a2831deb63b1ee61d0ab1c1a4810ce492378cb1c316fa289d"
PATCHED_SHA256 = "8c7cc2207d1147dcea1cc42a69a90bfa7830952f295194e7186d63dbcf0a6445"

REPLACEMENTS = (
    (
        '        std::string sfx = cfg_.precision == "int8" ? "_int8" : "";',
        '        const std::string main_sfx = cfg_.precision == "fp32" ? "" : "_int8";\n'
        '        const std::string acoustic_sfx = cfg_.precision == "int8" ? "_int8" : "";',
    ),
    (
        '        main_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/flow_lm_main" + sfx + ".onnx", opts_ar, "flow_lm_main" + sfx);\n'
        '        flow_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/flow_lm_flow" + sfx + ".onnx", opts_ar, "flow_lm_flow" + sfx);\n'
        '        dec_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/mimi_decoder" + sfx + ".onnx", opts_dec, "mimi_decoder" + sfx);',
        '        main_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/flow_lm_main" + main_sfx + ".onnx", opts_ar, "flow_lm_main" + main_sfx);\n'
        '        flow_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/flow_lm_flow" + acoustic_sfx + ".onnx", opts_ar, "flow_lm_flow" + acoustic_sfx);\n'
        '        dec_ = std::make_unique<OrtSession>(env, cfg_.models_dir + "/mimi_decoder" + acoustic_sfx + ".onnx", opts_dec, "mimi_decoder" + acoustic_sfx);',
    ),
    (
        '                "  --precision <int8|fp32>  Model precision (default: int8)\\n"',
        '                "  --precision <int8|mixed|fp32>  Model precision (default: int8)\\n"',
    ),
)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("source", type=Path)
    args = parser.parse_args()

    source = args.source.resolve(strict=True)
    source_mode = stat.S_IMODE(source.stat().st_mode)
    original = source.read_bytes()
    if digest(original) != ORIGINAL_SHA256:
        raise SystemExit("PocketTTS.cpp source does not match the pinned original")

    patched = original.decode("utf-8")
    for before, after in REPLACEMENTS:
        if patched.count(before) != 1:
            raise SystemExit("PocketTTS.cpp evaluation replacement is not unique")
        patched = patched.replace(before, after, 1)
    patched_bytes = patched.encode("utf-8")
    if digest(patched_bytes) != PATCHED_SHA256:
        raise SystemExit("PocketTTS.cpp patched source digest is unexpected")

    descriptor, temporary = tempfile.mkstemp(prefix=".pocket_tts.cpp.", dir=source.parent)
    try:
        with os.fdopen(descriptor, "wb") as output:
            os.fchmod(output.fileno(), source_mode)
            output.write(patched_bytes)
            output.flush()
            os.fsync(output.fileno())
        os.replace(temporary, source)
    finally:
        if os.path.exists(temporary):
            os.unlink(temporary)


if __name__ == "__main__":
    main()
