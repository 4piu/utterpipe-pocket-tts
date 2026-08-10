from __future__ import annotations

import importlib.util
from pathlib import Path
import tempfile
import unittest

import numpy as np
from scipy.io import wavfile


MODULE_PATH = Path(__file__).with_name("acoustic_compare.py")
SPEC = importlib.util.spec_from_file_location("acoustic_compare", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
acoustic_compare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(acoustic_compare)


class AcousticCompareTests(unittest.TestCase):
    def write_wav(self, path: Path, audio: np.ndarray) -> None:
        wavfile.write(path, acoustic_compare.EXPECTED_SAMPLE_RATE, audio.astype(np.float32))

    def speech_like_audio(self) -> np.ndarray:
        sample_rate = acoustic_compare.EXPECTED_SAMPLE_RATE
        time = np.arange(sample_rate * 2, dtype=np.float64) / sample_rate
        envelope = 0.5 + 0.5 * np.sin(2.0 * np.pi * 2.0 * time) ** 2
        return envelope * (
            0.25 * np.sin(2.0 * np.pi * 180.0 * time)
            + 0.08 * np.sin(2.0 * np.pi * 720.0 * time)
        )

    def test_identical_candidate_passes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            baseline = root / "baseline.wav"
            candidate = root / "candidate.wav"
            audio = self.speech_like_audio()
            self.write_wav(baseline, audio)
            self.write_wav(candidate, audio)

            result = acoustic_compare.compare_case(
                acoustic_compare.features(candidate),
                acoustic_compare.features(baseline),
            )

            self.assertFalse(result["overlay_artifact_detected"])
            self.assertAlmostEqual(
                result["candidate"]["high_frequency_fraction_p95"],
                result["baseline"]["high_frequency_fraction_p95"],
            )

    def test_high_frequency_overlay_fails(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            baseline = root / "baseline.wav"
            candidate = root / "candidate.wav"
            audio = self.speech_like_audio()
            sample_rate = acoustic_compare.EXPECTED_SAMPLE_RATE
            time = np.arange(audio.size, dtype=np.float64) / sample_rate
            overlay = np.zeros_like(audio)
            overlay[sample_rate // 2 : sample_rate * 3 // 2] = 0.2 * np.sin(
                2.0 * np.pi * 10_000.0 * time[sample_rate // 2 : sample_rate * 3 // 2]
            )
            self.write_wav(baseline, audio)
            self.write_wav(candidate, audio + overlay)

            result = acoustic_compare.compare_case(
                acoustic_compare.features(candidate),
                acoustic_compare.features(baseline),
            )

            self.assertTrue(result["overlay_artifact_detected"])
            self.assertGreater(
                result["high_frequency_ratio"],
                acoustic_compare.MINIMUM_EXCESS_HIGH_FREQUENCY_RATIO,
            )


if __name__ == "__main__":
    unittest.main()
