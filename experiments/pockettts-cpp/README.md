# PocketTTS.cpp evaluation harness

This experiment is a Mac-first go/no-go test for replacing the released
sherpa-onnx backend. It is not part of the provider binary and does not alter
the pinned model catalog.

The harness compiles directly against the C++ engine surface so it can measure
real callback delivery without the upstream shared library's unbounded queue.
It records initialization, warm incremental first audio, completion, generated
duration, real-time factor, callback count, callback-driven cancellation, and
process peak RSS. It never prints the input text, voice path, model path, or
audio samples. An optional WAV is retained only for an explicit listening test.

## Pinned source

- Repository: `https://github.com/VolgaGerm/PocketTTS.cpp`
- Commit: `e801e7d6c2692121a39e80ae525cb5265174a495`
- patched `pocket_tts.cpp` SHA-256:
  `8c7cc2207d1147dcea1cc42a69a90bfa7830952f295194e7186d63dbcf0a6445`
- rejected selective-INT8 `export_onnx.py` fixture SHA-256:
  `f34e4db09f0f4e676ecb96f08f535610b90819195aa209265a65ca3e698861ce`
- Source license: MIT
- ONNX Runtime: 1.23.2, MIT
- SentencePiece: 0.2.1, Apache-2.0

The upstream CMake build must first be configured so its pinned dependencies
exist beneath `_deps`. Do not use a moving source checkout or a different
dependency build silently. The harness rejects a different engine source file.
The evaluated dependency checkout resolved SentencePiece to
`31646a467d2051eb904e0b45de3a73e91fe1c1e3` and dr_libs to
`50bb723e6a459dbb781e26cefee4fd9ca6714d6a`; a production build must stop
fetching dr_libs from its moving `master` branch.

```sh
git clone https://github.com/VolgaGerm/PocketTTS.cpp pockettts-cpp-source
git -C pockettts-cpp-source checkout e801e7d6c2692121a39e80ae525cb5265174a495
python3 experiments/pockettts-cpp/patch_engine.py \
  /absolute/path/to/pockettts-cpp-source/pocket_tts.cpp
cmake -S pockettts-cpp-source -B pockettts-cpp-source/build \
  -DCMAKE_BUILD_TYPE=Release
cmake --build pockettts-cpp-source/build --target pocket-tts --parallel 6

cmake -S experiments/pockettts-cpp -B target/pockettts-cpp-evaluation \
  -DCMAKE_BUILD_TYPE=Release \
  -DPOCKETTTS_CPP_SOURCE_DIR=/absolute/path/to/pockettts-cpp-source \
  -DPOCKETTTS_CPP_BUILD_DIR=/absolute/path/to/pockettts-cpp-source/build
cmake --build target/pockettts-cpp-evaluation --parallel 6
```

Run it only with a complete model bundle exported for this exact runtime. The
current sherpa model directory is not compatible and must not be made to look
compatible by renaming files.

## Reproducible English export

The upstream exporter otherwise downloads mutable `main` artifacts and expects
a configuration removed by newer Pocket releases. The evaluation instead pins:

- PocketTTS.cpp `export_onnx.py` SHA-256
  `a395b3427c555ccef260dba924ee1383f7d0890f93576985c772d5585723dc56`;
- Kyutai source commit
  `ef69ab86521d4bedcd1fda861d70d5c05e3a939a`, including
  `pocket_tts/config/b6369a24.yaml` SHA-256
  `8366d1be65dfbea6b9ff439ac7830ac295ee4d85e71d52555689ded1a6cc94a5`;
- `Verylicious/pocket-tts-ungated` revision
  `fa5a0a3a8c5f8abb79ad6706cf5744fc370ee32c`;
- `tts_b6369a24.safetensors`, 235,738,732 bytes, SHA-256
  `a4246e239af0f35a1c495b6d180961a6f10b379dc24dd537f64c695c08e4e216`;
- `tokenizer.model`, 59,339 bytes, SHA-256
  `d461765ae179566678c93091c5fa6f2984c31bbe990bf1aa62d92c64d91bc3f6`.

Those two model files are CC-BY-4.0 derivatives of Kyutai's Pocket TTS weights
and remain subject to the upstream prohibited-use statement. Obtain explicit
acknowledgement before downloading them. Pre-stage the verified files as
`models/.cache/tts_b6369a24.safetensors` and `models/tokenizer.model`; the
pinned exporter then sees both files locally and performs no model download.
Do not run the export if either digest differs.

The isolated export environment uses Python 3.12, the Kyutai commit's frozen
lock (including PyTorch 2.10.0), ONNX 1.19.1, and ONNX Runtime 1.23.2. The
exporter's own numerical validation must pass before the C++ harness is run.

PocketTTS.cpp's generic ONNX dynamic INT8 is not acoustically acceptable. A
natural-reference listening test first localized a severe word-level failure to
the FFN `linear2` contraction family. A selective experiment kept all six
contractions FP32 and quantized the other 19 backbone projections. It fixed the
original sentence but failed two of five additional corpus cases with loud,
high-frequency overlays. Restoring the flow network and Mimi decoder to FP32 did
not remove those failures. Full C++ FP32 and Kyutai's official PyTorch INT8 were
clean on the same sentences.

The selective policy is rejected, not a release configuration. The
`patch_rejected_selective_exporter.py` fixture reproduces its exact 19-node
graph only so the acoustic detector retains a known-positive regression case;
it verifies the six-layer layout and fails closed on changed node names or
counts. Do not distribute the resulting model. PocketTTS.cpp FP32 is the only
profile still under evaluation. Numerical validation remains necessary but is
not an acoustic-quality gate.

The engine patch adds `mixed` graph selection for diagnosis. `fp32` uses all
FP32 graphs; `mixed` selects an `_int8` backbone with FP32 flow and decoder;
`int8` selects all three `_int8` graphs. Neither quantized mode is promotable
with the current exporter.

This differs from Kyutai's [documented dynamic-INT8 configuration][kyutai-quant],
which quantizes PyTorch FlowLM attention and FFN modules while retaining the
flow-matching network and Mimi decoder in FP32. Its [pinned evaluation
script][kyutai-quant-eval] is also the minimum reference for expanding this
experiment's release corpus; numerical ONNX agreement alone is insufficient.

```sh
target/pockettts-cpp-evaluation/pockettts-cpp-evaluation \
  --models /absolute/path/to/models \
  --voice /absolute/path/to/reference.wav \
  --text-file /absolute/path/to/benchmark-text.txt \
  --threads 2 \
  --seed 42 \
  --warmups 2 \
  --iterations 10 \
  --output /absolute/path/to/listening-check.wav
```

`--text` is also accepted for a short inline input. Prefer `--text-file` when
the process argument list must not contain the benchmark text. Synthesis is
bounded to ten minutes of generated audio per iteration so a broken model
cannot grow the harness indefinitely.

The harness resets the upstream global RNG to `--seed` before every warmup,
measurement, and cancellation attempt. This makes identical evaluation inputs
repeatable. A production adapter must replace that global state with a safe
per-request seed rather than relying on this single-threaded test hook.

Run the fixed regression corpus after every exporter, model, runtime, or
quantization change:

```sh
python3 experiments/pockettts-cpp/acoustic_regression.py \
  --benchmark target/pockettts-cpp-evaluation/pockettts-cpp-evaluation \
  --models /absolute/path/to/models \
  --voice /absolute/path/to/reference.wav \
  --output-dir target/pockettts-cpp-acoustic-regression \
  --precision int8 --seed 42 --threads 2
```

The runner covers the known `runtime` regression plus short status speech,
sibilants, plosives, numbers and punctuation, and a longer message. It requires
each WAV to be byte-identical across two fresh processes and retains a manifest
with hashes and timing reports. A human must still listen to every WAV; the
manifest deliberately records acoustic review as pending because determinism
and tensor tolerances cannot establish intelligibility.

Compare a candidate corpus with a separately generated FP32 corpus using the
pinned export environment, which already contains NumPy and SciPy:

```sh
python experiments/pockettts-cpp/acoustic_compare.py \
  --candidate-manifest target/candidate/manifest.json \
  --baseline-manifest target/fp32/manifest.json \
  --output target/acoustic-comparison.json
```

The provisional detector peak-normalizes each WAV and checks for excess loud-
frame energy above 8 kHz relative to FP32. It identifies the two human-reported
overlay failures and passes the four clean cases; FP32 compared with itself also
passes. This threshold is a positive-control regression, not yet a general
speech-quality classifier. Calibrate it across more voices, seeds, and text,
then combine it with ASR WER/CER, SNR, a perceptual metric, and stratified human
review before release.

[kyutai-quant]: https://kyutai-labs.github.io/pocket-tts/quantization/
[kyutai-quant-eval]: https://github.com/kyutai-labs/pocket-tts/blob/ef69ab86521d4bedcd1fda861d70d5c05e3a939a/scripts/evaluate_quantization.py

Model weights and converted ONNX artifacts are separate works under their own
terms. Keep evaluation downloads outside the repository and record an immutable
revision, every selected file size and SHA-256, upstream attribution, and the
user's explicit acknowledgement before downloading them.

## Promotion gates

Do not start Windows/Linux integration or replace the released backend unless
the Mac run demonstrates intelligible audio, materially lower warm first-audio
latency or RSS than sherpa, bounded delivery, and prompt callback cancellation.
A production adapter additionally needs a narrow stable C ABI, structured
errors, explicit seed and cache roots, pinned source archives, dependency
notices, and reproducible platform packaging.
