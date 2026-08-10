#!/usr/bin/env python3
"""Compare a PocketTTS.cpp corpus with its FP32 acoustic baseline."""

from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path

import numpy as np
from scipy.io import wavfile
from scipy.signal import stft


SCHEMA = "pockettts_cpp.acoustic_comparison/1"
EXPECTED_SAMPLE_RATE = 24_000
NORMALIZED_PEAK = 0.5
LOUD_FRAME_DB = -35.0
HIGH_FREQUENCY_HZ = 8_000
HIGH_FREQUENCY_PERCENTILE = 95
MINIMUM_EXCESS_HIGH_FREQUENCY_RATIO = 20.0
MINIMUM_EXCESS_HIGH_FREQUENCY_FRACTION = 0.02


def load_manifest(path: Path) -> tuple[Path, dict[str, object]]:
    resolved = path.resolve(strict=True)
    manifest = json.loads(resolved.read_text(encoding="utf-8"))
    if manifest.get("schema") != "pockettts_cpp.acoustic_regression/1":
        raise ValueError("input has an unsupported acoustic-regression schema")
    return resolved, manifest


def case_map(manifest: dict[str, object]) -> dict[str, dict[str, object]]:
    cases = manifest.get("cases")
    if not isinstance(cases, list) or not cases:
        raise ValueError("acoustic-regression manifest has no cases")
    result = {}
    for case in cases:
        if not isinstance(case, dict) or not isinstance(case.get("id"), str):
            raise ValueError("acoustic-regression manifest has an invalid case")
        case_id = case["id"]
        if case_id in result:
            raise ValueError("acoustic-regression manifest has duplicate case IDs")
        result[case_id] = case
    return result


def resolve_wav(manifest_path: Path, case: dict[str, object]) -> Path:
    name = case.get("wav")
    if not isinstance(name, str):
        raise ValueError("acoustic-regression case has no WAV name")
    root = manifest_path.parent.resolve(strict=True)
    resolved = (root / name).resolve(strict=True)
    if resolved.parent != root:
        raise ValueError("acoustic-regression WAV must be beside its manifest")
    return resolved


def normalized_audio(path: Path) -> np.ndarray:
    sample_rate, source = wavfile.read(path)
    if sample_rate != EXPECTED_SAMPLE_RATE or source.ndim != 1 or source.size < 2:
        raise ValueError("comparison WAV must be nonempty 24 kHz mono audio")
    audio = source.astype(np.float64)
    if np.issubdtype(source.dtype, np.integer):
        info = np.iinfo(source.dtype)
        audio /= max(abs(info.min), info.max)
    if not np.isfinite(audio).all():
        raise ValueError("comparison WAV contains a non-finite sample")
    peak = float(np.max(np.abs(audio)))
    if not math.isfinite(peak) or peak <= 1e-8:
        raise ValueError("comparison WAV is silent")
    return audio * (NORMALIZED_PEAK / peak)


def features(path: Path) -> dict[str, float | int]:
    audio = normalized_audio(path)
    frequencies, _, spectrum = stft(
        audio,
        fs=EXPECTED_SAMPLE_RATE,
        nperseg=480,
        noverlap=240,
        boundary=None,
        padded=False,
    )
    power = np.abs(spectrum) ** 2 + 1e-20
    total_power = power.sum(axis=0)
    loud = 10.0 * np.log10(total_power) > LOUD_FRAME_DB
    if not np.any(loud):
        raise ValueError("comparison WAV has no loud analysis frames")
    high_frequency = power[frequencies >= HIGH_FREQUENCY_HZ].sum(axis=0) / total_power
    differences = np.abs(np.diff(audio))
    return {
        "sample_count": int(audio.size),
        "duration_ms": float(audio.size / EXPECTED_SAMPLE_RATE * 1000.0),
        "loud_frame_count": int(np.count_nonzero(loud)),
        "high_frequency_fraction_p95": float(
            np.percentile(high_frequency[loud], HIGH_FREQUENCY_PERCENTILE)
        ),
        "sample_jump_p99_99": float(np.percentile(differences, 99.99)),
    }


def compare_case(candidate: dict[str, float | int], baseline: dict[str, float | int]) -> dict[str, object]:
    candidate_high = float(candidate["high_frequency_fraction_p95"])
    baseline_high = float(baseline["high_frequency_fraction_p95"])
    ratio = candidate_high / max(baseline_high, 1e-12)
    overlay_detected = (
        candidate_high > MINIMUM_EXCESS_HIGH_FREQUENCY_FRACTION
        and ratio > MINIMUM_EXCESS_HIGH_FREQUENCY_RATIO
    )
    return {
        "candidate": candidate,
        "baseline": baseline,
        "high_frequency_ratio": ratio,
        "overlay_artifact_detected": overlay_detected,
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--candidate-manifest", required=True, type=Path)
    parser.add_argument("--baseline-manifest", required=True, type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    candidate_path, candidate_manifest = load_manifest(args.candidate_manifest)
    baseline_path, baseline_manifest = load_manifest(args.baseline_manifest)
    candidate_cases = case_map(candidate_manifest)
    baseline_cases = case_map(baseline_manifest)
    if candidate_cases.keys() != baseline_cases.keys():
        raise SystemExit("candidate and baseline case IDs differ")

    results = []
    failed = []
    for case_id, candidate_case in candidate_cases.items():
        baseline_case = baseline_cases[case_id]
        if candidate_case.get("text") != baseline_case.get("text"):
            raise SystemExit(f"{case_id}: candidate and baseline text differ")
        result = compare_case(
            features(resolve_wav(candidate_path, candidate_case)),
            features(resolve_wav(baseline_path, baseline_case)),
        )
        result["id"] = case_id
        results.append(result)
        if result["overlay_artifact_detected"]:
            failed.append(case_id)

    report = {
        "schema": SCHEMA,
        "method": {
            "normalized_peak": NORMALIZED_PEAK,
            "loud_frame_db": LOUD_FRAME_DB,
            "high_frequency_hz": HIGH_FREQUENCY_HZ,
            "high_frequency_percentile": HIGH_FREQUENCY_PERCENTILE,
            "minimum_excess_high_frequency_ratio": MINIMUM_EXCESS_HIGH_FREQUENCY_RATIO,
            "minimum_excess_high_frequency_fraction": MINIMUM_EXCESS_HIGH_FREQUENCY_FRACTION,
            "status": "provisional; requires broader multi-voice calibration",
        },
        "failed_case_ids": failed,
        "cases": results,
    }
    encoded = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.output:
        output = args.output.resolve()
        output.parent.mkdir(parents=True, exist_ok=True)
        temporary = output.with_name(f".{output.name}.new")
        temporary.write_text(encoded, encoding="utf-8")
        os.replace(temporary, output)
    print(encoded, end="")
    raise SystemExit(1 if failed else 0)


if __name__ == "__main__":
    main()
