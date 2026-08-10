#!/usr/bin/env python3
"""Generate the fixed PocketTTS.cpp human-listening regression corpus."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


CORPUS = (
    (
        "runtime-regression",
        "This is a standardized Pocket TTS runtime benchmark sentence",
        "The word 'runtime' must be clear and free of whisper-like artifacts.",
    ),
    (
        "short-status",
        "Agent Speak is ready.",
        "Short status message; check onset, ending, and every consonant.",
    ),
    (
        "sibilants",
        "Six silent systems synthesized smooth status signals.",
        "Check sibilants for hiss, metallic ringing, and unstable volume.",
    ),
    (
        "plosives",
        "Pack both playback buffers before the prompt begins.",
        "Check p, b, and t sounds for clicks, bursts, and dropped syllables.",
    ),
    (
        "numbers-and-punctuation",
        "Queue items 7, 18, and 42; then pause, cancel, and continue.",
        "Check number pronunciation, pauses, and transitions after punctuation.",
    ),
    (
        "longer-message",
        "The local speech provider finished initialization and can now report progress without interrupting the audio already playing.",
        "Check sustained clarity, pacing, and late-sentence autoregressive drift.",
    ),
)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def run_once(
    benchmark: Path,
    models: Path,
    voice: Path,
    text_file: Path,
    output: Path,
    precision: str,
    seed: int,
    threads: int,
) -> dict[str, object]:
    completed = subprocess.run(
        (
            str(benchmark),
            "--models",
            str(models),
            "--voice",
            str(voice),
            "--text-file",
            str(text_file),
            "--precision",
            precision,
            "--seed",
            str(seed),
            "--threads",
            str(threads),
            "--warmups",
            "1",
            "--iterations",
            "1",
            "--output",
            str(output),
        ),
        check=True,
        capture_output=True,
        text=True,
        timeout=120,
    )
    return json.loads(completed.stdout)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--benchmark", required=True, type=Path)
    parser.add_argument("--models", required=True, type=Path)
    parser.add_argument("--voice", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--precision", choices=("int8", "mixed", "fp32"), default="int8")
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--threads", type=int, default=2)
    args = parser.parse_args()

    benchmark = args.benchmark.resolve(strict=True)
    models = args.models.resolve(strict=True)
    voice = args.voice.resolve(strict=True)
    if not 0 <= args.seed <= 2**32 - 1 or not 1 <= args.threads <= 64:
        raise SystemExit("seed or thread count is outside the benchmark bounds")

    output_dir = args.output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    records = []
    with tempfile.TemporaryDirectory(prefix=".acoustic-regression.", dir=output_dir) as temporary:
        staging = Path(temporary)
        isolated_voice = staging / "voice" / "reference.wav"
        isolated_voice.parent.mkdir()
        shutil.copyfile(voice, isolated_voice)
        for case_id, text, listening_check in CORPUS:
            text_file = staging / f"{case_id}.txt"
            first = staging / f"{case_id}.first.wav"
            second = staging / f"{case_id}.second.wav"
            text_file.write_text(text, encoding="utf-8")
            first_report = run_once(
                benchmark, models, isolated_voice, text_file, first,
                args.precision, args.seed, args.threads,
            )
            second_report = run_once(
                benchmark, models, isolated_voice, text_file, second,
                args.precision, args.seed, args.threads,
            )
            first_hash = sha256(first)
            if first_hash != sha256(second):
                raise SystemExit(f"{case_id}: fresh-process output is not deterministic")
            records.append(
                {
                    "id": case_id,
                    "text": text,
                    "listening_check": listening_check,
                    "wav": f"{case_id}.wav",
                    "sha256": first_hash,
                    "first_process": first_report,
                    "second_process": second_report,
                }
            )

        manifest = {
            "schema": "pockettts_cpp.acoustic_regression/1",
            "precision": args.precision,
            "seed": args.seed,
            "threads": args.threads,
            "voice_cache": "isolated; first process cold, subsequent processes warm",
            "determinism": "byte-identical across two fresh processes",
            "acoustic_review": "pending_human_listening",
            "cases": records,
        }
        staged_manifest = staging / "manifest.json"
        staged_manifest.write_text(
            json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        for record in records:
            os.replace(staging / f"{record['id']}.first.wav", output_dir / record["wav"])
        manifest_path = output_dir / "manifest.json"
        os.replace(staged_manifest, manifest_path)
    print(json.dumps({"manifest": str(manifest_path), "cases": len(records)}))


if __name__ == "__main__":
    main()
