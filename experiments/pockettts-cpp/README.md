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
- `pocket_tts.cpp` SHA-256:
  `c9a844bd66c85d1a2831deb63b1ee61d0ab1c1a4810ce492378cb1c316fa289d`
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

```sh
target/pockettts-cpp-evaluation/pockettts-cpp-evaluation \
  --models /absolute/path/to/models \
  --voice /absolute/path/to/reference.wav \
  --text-file /absolute/path/to/benchmark-text.txt \
  --threads 2 \
  --warmups 2 \
  --iterations 10 \
  --output /absolute/path/to/listening-check.wav
```

`--text` is also accepted for a short inline input. Prefer `--text-file` when
the process argument list must not contain the benchmark text. Synthesis is
bounded to ten minutes of generated audio per iteration so a broken model
cannot grow the harness indefinitely.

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
