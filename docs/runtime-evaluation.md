# Pocket runtime evaluation

This experiment compares runtimes before replacing the released sherpa-onnx
backend. A candidate is not selected only because it can load a newer model: it
must preserve the provider's cross-platform, offline, incremental, cancellable,
and single-executable behavior. A release candidate must support Windows,
macOS, and Linux; a platform-specific port may be useful for investigation but
does not enter the shortlist.

## Current benchmark support

The generic UtterPipe conformance runner verifies framing and synthesis but is
not a performance benchmark. The ignored real-model test verifies genuine
incremental output, cancellation, warm reuse, and asset leases; it does not
produce reusable measurements.

This branch adds `examples/runtime_benchmark.rs` for current-backend diagnostics.
It measures engine load, time to first callback audio, completion latency,
output duration, real-time factor, callback count, and deterministic PCM
identity. It uses already-prepared provider storage so downloads and archive
extraction are never mixed into synthesis measurements:

```text
SHERPA_ONNX_ARCHIVE_DIR=/absolute/sherpa-onnx-prebuilt \
  cargo run --release --example runtime_benchmark -- \
  --voice voice-zero-caro-davy --warmup 2 --iterations 10 --threads 2
```

The result is versioned JSON. It intentionally does not claim to measure whole
process startup, peak memory, GPU memory, or energy yet. Those measurements need
an outer platform-specific sampler.

Most synthesis measurements are provider-neutral and should become an
`utterpipe-benchmark` developer command: process startup, initialization, first
incremental audio, completion, output duration, real-time factor, byte/frame
counts, cancellation, and shutdown. That runner can compare Pocket TTS, eSpeak
NG, and future local providers through the same wire contract. Keep this small
provider-internal harness for measurements the protocol cannot separate, such
as native engine construction and model loading. The two layers must share a
versioned result schema where their measurements overlap.

A 2026-08-10 harness smoke on the development Apple-silicon Mac used the pinned
INT8 model, two threads, one warmup, and five measured runs. Engine creation was
274 ms; warm p50 first audio was 498 ms, completion was 702 ms, and real-time
factor was 0.135 for 5.2 seconds of output. The input was a generated synthetic
reference suitable for validating timing and determinism, not voice quality.

The provider-neutral `utterpipe-benchmark` prototype was then run on the same
Apple M4 host with two warmups, ten measured runs, and the same 60-code-point
text. RSS is the direct provider process sampled every 20 ms; its peak is a
lower bound. Byte sizes are logical file sizes.

| Provider / delivery | Initialize | First audio p50 / p95 | Completion p50 / p95 | RTF p50 / p95 | Steady / sampled-peak RSS | Executable | Provider data | Cache |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| eSpeak NG complete WAV | 22 ms | Not available | 15.9 / 17.0 ms | 0.00505 / 0.00540 | 4.39 / 4.77 MB | 20.28 MB | 0 | 18.46 MB |
| Pocket complete WAV | 605 ms | Not available | 690 / 709 ms | 0.1328 / 0.1363 | 670.61 / 671.61 MB | 22.49 MB | 198.55 MB | 98.34 MB |
| Pocket incremental PCM | 590 ms | 491 / 518 ms | 694 / 727 ms | 0.1334 / 0.1397 | 669.04 / 670.48 MB | 22.49 MB | 198.55 MB | 98.34 MB |

The generic Pocket incremental result closely matches the internal harness:
491 versus 498 ms first audio, 694 versus 702 ms completion, and 0.133 versus
0.135 RTF. This is evidence that protocol framing and the sampler do not
materially distort this workload. The large approximately 670 MB resident
footprint is a more important engine-selection result than the 22.5 MB provider
executable. Provider data contains the installed model and normalized synthetic
voice; the separately removable cache contains the downloaded model archive.

Two after-first-audio Pocket cancellation attempts were both accepted. Median
acknowledgement was 0.056 ms and terminal cleanup was 62.1 ms after the request,
with zero audio frames observed after acknowledgement. Two zero-delay eSpeak
cancellations were also accepted; median acknowledgement was 0.089 ms and
terminal cleanup was 0.308 ms. These cancellation trials measure control and
cleanup behavior, not voice quality.

The same Pocket incremental workload was then built and exercised from isolated
checkouts on the Windows and Linux development hosts. Both used the identical
transferred model store and synthetic reference, two warmups, ten measurements,
two inference threads, and two after-first-audio cancellation attempts.

| Host | Initialize | First audio p50 / p95 | Completion p50 / p95 | RTF p50 / p95 | Steady / sampled-peak RSS | Executable |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows 11, Ryzen 7 9800X3D | 539 ms | 558 / 572 ms | 703 / 717 ms | 0.1373 / 0.1400 | 628.06 / 628.07 MB | 24.06 MB |
| Manjaro Linux, Core i9-12900K | 571 ms | 666 / 678 ms | 779 / 792 ms | 0.2212 / 0.2250 | 603.76 / 603.76 MB | 35.51 MB |

Both hosts completed real incremental synthesis and accepted both cancellation
requests without emitting audio after acknowledgement. Median acknowledgement /
terminal-cleanup latency was 0.101 / 46.9 ms on Windows and 0.179 / 58.2 ms on
Linux. Provider data remained 198.55 MB, the removable archive cache remained
98.34 MB, and neither store grew during measurement.

The seeded output was stable across all ten iterations on each host, but it was
not bit-identical across hosts. The same text and reference produced 5.20 seconds
on macOS, 5.12 seconds on Windows, and 3.52 seconds on Linux, with different PCM
hashes. Do not promise cross-platform acoustic reproducibility for the current
sherpa backend. The synthetic reference establishes runtime and protocol
behavior only; intelligibility and severe-artifact screening still require a
consented natural reference and listening evaluation.

The current eSpeak comparator was also rebuilt and measured from isolated
checkouts. A Windows verbatim-path compatibility fix was required before the
benchmark's canonical absolute cache roots worked with eSpeak's narrow CRT file
API.

| Host | Initialize | Completion p50 / p95 | RTF p50 / p95 | Steady / sampled-peak RSS | Executable |
| --- | ---: | ---: | ---: | ---: | ---: |
| Apple M4 macOS | 22 ms | 15.9 / 17.0 ms | 0.00505 / 0.00540 | 4.39 / 4.77 MB | 20.28 MB |
| Windows 11, Ryzen 7 9800X3D | 276 ms | 43.7 / 44.6 ms | 0.01396 / 0.01426 | 27.64 / 27.67 MB | 20.57 MB |
| Manjaro Linux, Core i9-12900K | 10 ms | 10.5 / 10.7 ms | 0.00336 / 0.00341 | 28.36 / 29.90 MB | 20.46 MB |

Windows and Linux produced the same deterministic 138,076-byte, 3.130-second
WAV. Each reconstructed eSpeak cache contained 18.46 MB across 515 files.

## Candidate set

| Runtime | Role in evaluation | Three-platform evidence | Deployment concern |
| --- | --- | --- | --- |
| Current sherpa-onnx 1.13.4 | Released CPU baseline | Real incremental synthesis and cancellation now pass on Windows, macOS, and Linux | Proven static cross-platform integration; output is not acoustically reproducible across hosts |
| `audio.cpp` Pocket implementation | Native candidate | Documents native Windows, macOS, and Linux builds | Large fast-moving multi-model GGML runtime; evaluate a Pocket-only composite build |
| `PocketTTS.cpp` | Compact native candidate | Documents Windows, macOS, and Linux CMake builds | Attractive C FFI and streaming surface, but model-generation coverage must be proven after engine selection |

Documentation is only admission evidence. Before selection, a candidate must
build and complete real synthesis on the development Mac, Windows 11 machine,
and Manjaro Linux machine. Platform-specific runtimes such as MLX are excluded.
The official Python implementation may be used as an acoustic behavior oracle,
but it is not a provider-engine candidate unless it independently meets the
same distribution and platform gates.

Do not add a community model repository or promise a model catalog for a
candidate engine before the engine decision. Once the runtime is selected,
choose only model artifacts whose architecture, tokenizer, voice state, license,
integrity, and output have been verified with that exact runtime.

### Candidate probe results

`audio.cpp` was built at commit
`a48cc34f326fdb482a1bcc2f7441b160f5900f7d` as a Pocket-only macOS arm64
composite. The portable CPU executable was 4.45 MB stripped and linked only
macOS system libraries. That footprint is attractive, but its Pocket session
is offline-only: it returns one complete result and exposes neither partial
audio nor cooperative cancellation. It also requires safetensors or its own
GGUF package rather than the installed sherpa ONNX bundle. Keep it on the watch
list; do not implement an UtterPipe adapter until its Pocket API can preserve
incremental delivery and cancellation.

`PocketTTS.cpp` was built at commit
`e801e7d6c2692121a39e80ae525cb5265174a495`. Its macOS arm64 CLI was 1.43 MB;
the arm64 slice of ONNX Runtime was 35.14 MB, for 36.57 MB before models and
notices. Its internal callback is genuinely pipelined and returning `false`
stops generation at a decoded-chunk boundary. The published FFI is not a safe
provider boundary: it adds an unbounded queue, has no race-safe cancel call or
structured terminal error, and combines abort, blocking join, and destruction.
The stock macOS shared-library target and packaged rpaths are also broken.

The current PocketTTS.cpp exporter and runtime remain tied to the old
six-layer English architecture. They cannot load the installed sherpa bundle,
official safetensors directly, or current multilingual/24-layer models. The
upstream exporter also references a removed configuration file. A community
export is not promoted merely because its filenames look suitable; its graph
state layout, tokenizer, extra learned tensors, bundle contract, revision,
hashes, license, and listening behavior all need exact verification.

This branch therefore starts with
[`experiments/pockettts-cpp`](../experiments/pockettts-cpp/README.md), a
Mac-first direct-callback harness. It excludes the published FFI queue and
records initialization, first audio, completion, RTF, frame count,
callback-driven cancellation, peak RSS, and an optional listening file. It is
an evaluation boundary, not a replacement backend.

#### Mac synthesis gate

The pinned English weights were exported locally after explicit CC-BY-4.0 and
acceptable-use acknowledgement. The exporter produced all eight graphs. Every
INT8 validation passed. FP32 validation was rejected because deterministic
state/EOS comparisons exceeded upstream's tolerance by approximately
0.001–0.002, although the separate FP32 flow and decoder checks passed. Do not
publish or benchmark the all-FP32 profile from this export.

Upstream clock-seeds one global RNG and exposes no request seed. Before the
evaluation harness reset that RNG, identical text produced between 4.4 seconds
and the 40-second generation ceiling. The harness now resets seed 42 before
every attempt; both INT8 and mixed output are byte-identical across fresh
processes. A production adapter needs a per-request, instance-safe seed.

The initial mixed evaluation patch selected the original per-tensor INT8
transformer backbone and the separately validated FP32 flow network and Mimi
decoder. The same Apple M4, two threads, synthetic timing reference,
60-code-point text, two warmups, and ten measured runs produced:

| Runtime / precision | Initialize | First audio p50 / p95 | Completion p50 / p95 | RTF p50 / p95 | Native/sampled peak RSS | Installed model files | Runtime files |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| PocketTTS.cpp INT8 | 192 ms | 20.0 / 22.7 ms | 350 / 356 ms | 0.0795 / 0.0810 | 501 MB | 197.57 MB | 36.57 MB |
| PocketTTS.cpp mixed | 210 ms | 22.0 / 22.2 ms | 655 / 663 ms | 0.0921 / 0.0932 | 672 MB | 245.51 MB | 36.57 MB |
| sherpa-onnx INT8 | 619 ms | 407 / 424 ms | 559 / 574 ms | 0.1369 / 0.1408 | at least 651 MB | 198.55 MB | 22.49 MB |

The outputs differ acoustically and in duration: seeded PocketTTS.cpp INT8 was
4.40 seconds, mixed was 7.12 seconds, and sherpa was 4.08 seconds. RTF is the
fairer completion comparison. PocketTTS.cpp's after-first-audio callback
returned in 1.2–1.5 ms, but a production C ABI must still expose a race-safe
cancel request, bounded queues, and structured terminal status.

With no voice cache, PocketTTS.cpp INT8 first audio was 270 ms, completion was
592 ms, and native peak RSS was 655 MB. Its 1.75 MB embedding/KV cache reduced
warm first audio to approximately 20 ms and the seeded short-run peak to
approximately 500 MB. Cache identity must include model generation, precision,
and reference content rather than only the source path and modification time.

Those original per-tensor profiles failed the first acoustic gate with serious
artifacts and noise. Because the shared synthetic timing reference was not
suitable for subjective quality evaluation, the controlled rerun used the
pinned, natural `voice-zero-caro-davy` recording from Kyutai's Voice-Zero
collection. Official PyTorch FP32 and C++ FP32 were clear, while original C++
INT8 and mixed consistently corrupted the word `runtime`. This isolated the
defect to the INT8 autoregressive backbone rather than PocketTTS.cpp, the model,
the reference, the flow network, or the Mimi decoder.

Projection-level listening tests initially found that attention and every FFN
`linear1` expansion were safe to quantize. The `linear2` tests failed for
individual layers 0 and 3; layer pairs 1–2 and 4–5; both three-layer halves;
all six together; and per-channel quantization. A selective experiment kept all
six contractions FP32 and quantized the other 19 backbone projections. With the
natural reference, seed 42, two threads, two warmups, and ten measurements, it
gave:

| Profile | First audio p50 | Completion p50 | Output | Backbone files | Listening result |
| --- | ---: | ---: | ---: | ---: | --- |
| C++ FP32 | 45.7 ms | 533 ms | 4.48 s | 302 MB | clean controls; evaluation continues |
| selective backbone + FP32 acoustics | 30.5 ms | 482 ms | 4.64 s | 151 MB | rejected by extended corpus |
| selective backbone + INT8 acoustics | 28.6 ms | 406 ms | 4.64 s | 151 MB | rejected by extended corpus |
| original per-tensor INT8 backbone + FP32 acoustics | 23.0 ms | 443 ms | 4.48 s | 76 MB | severe `runtime` artifact |
| per-channel INT8 backbone + FP32 acoustics | 23.1 ms | 456 ms | 4.64 s | 76 MB | severe `runtime` artifact |

The apparent selective-profile gain is not usable. It passed the original
`runtime` sentence, short status, sibilant, and plosive checks, but inserted loud
noise over words in the numbers/punctuation and longer-message cases. Restoring
the flow network and Mimi decoder to FP32 did not remove the same artifacts;
full C++ FP32 and official PyTorch INT8 controls were correct. The rejected
corpus remains byte-identical across fresh processes, proving again that
determinism is not an acoustic-quality check.

The failure is specific to PocketTTS.cpp's custom ONNX INT8 path, not evidence
that the model cannot be quantized. Kyutai's [supported configuration][kyutai-quant]
quantizes the PyTorch FlowLM attention and FFN layers but keeps the flow-matching
network and Mimi decoder FP32. Its [pinned evaluation script][kyutai-quant-eval]
uses a paragraph across eight voices plus numbers, rare words, punctuation,
short speech, SNR, PESQ, Whisper WER, and manual listening. PocketTTS.cpp's
[broad ONNX MatMul quantization][cpp-exporter] is a separate community
implementation and has no upstream compatibility guarantee.

At the pinned Kyutai commit, both torchao and torch.ao quantized models failed
custom-WAV voice-state initialization because the state code reads
`in_proj.weight.device` after the quantized linear exposes `weight` as a
function. The clean official INT8 acoustic control therefore computed the voice
state in FP32 before applying the documented transformer quantization. It is a
quality oracle, not evidence that this pinned official bootstrap path is usable.

A provisional FP32-relative detector peak-normalizes the WAVs and measures loud-
frame energy above 8 kHz. It flags exactly the two reported overlay failures and
passes the four clean cases; FP32 compared with itself passes all six. The
numbers case had a candidate/baseline excess ratio above 4,000 and the longer
message above 90. Treat this only as a known-failure regression until it is
calibrated across a substantially larger text, voice, and seed matrix and
combined with ASR, perceptual metrics, and human review.

PocketTTS.cpp FP32 is the only profile still under evaluation. Further
engineering also requires broader FP32 acoustic testing, bounded internal
backpressure, per-request RNG state, explicit cache roots, an error-safe C ABI,
and an UtterPipe adapter before the provider-neutral benchmark can validate
wire behavior.

[kyutai-quant]: https://kyutai-labs.github.io/pocket-tts/quantization/
[kyutai-quant-eval]: https://github.com/kyutai-labs/pocket-tts/blob/ef69ab86521d4bedcd1fda861d70d5c05e3a939a/scripts/evaluate_quantization.py
[cpp-exporter]: https://github.com/VolgaGerm/PocketTTS.cpp/blob/e801e7d6c2692121a39e80ae525cb5265174a495/export_onnx.py

## Artifact observations

Public Hugging Face metadata at revision
`4c8ad48f8a003909bc4f1122cbe88a4252124621` reports approximately 219 MB for an
official 6-layer `model.safetensors` and 672 MB for a 24-layer model. These are
illustrative upstream model payloads, not selected provider artifacts or
complete installed-runtime sizes. Selecting and integrating converted model
repositories is deferred until after the engine decision.

The official repository contains two different kinds of safetensors:

- `languages/<language>/model.safetensors` contains model weights;
- `languages/<language>/embeddings/*.safetensors` contains a precomputed voice
  state/KV cache tied to that model generation and language.

They are inputs for the official implementation, not directly compatible with
the current sherpa backend. The official gated model page should be cited as
upstream provenance and terms, but the quick start must not imply that manually
downloading one file installs a usable model. If the selected future engine
consumes these weights directly, its catalog/download flow must support explicit
Hugging Face authentication and license acceptance.

## Measurement matrix

Use the same consented reference recordings, language-matched texts, seeds,
warmup count, and measured iterations for every runtime. Evaluate at least:

- real synthesis on Windows, macOS, and Linux for every candidate;
- one lightweight model/precision profile supported by every candidate;
- additional language, quality, or model-depth profiles only after compatible
  artifacts have been selected for the winning engine;
- CPU INT8/Q8 and native precision;
- CUDA native precision and quantized execution where NVIDIA hardware exists;
- Metal and native CPU on Apple Silicon where the candidate supports them.

Record cold process and model load separately from first uncached voice
conditioning and warm synthesis. For every release build record the provider
executable size, every shipped DLL/dylib/shared object, compressed package size,
and total installed runtime bytes without model or voice assets. For every run
collect time to first playable audio, completion latency, generated duration,
real-time factor, steady and peak resident memory, model-resident memory, GPU
memory where applicable, persistent cache growth, and cancellation latency.
Sample CPU package energy, GPU energy, and wall energy when the platform exposes
trustworthy counters. Report medians and p95 values rather than a single best
run.

GPU execution is not presumed faster or more efficient. Pocket TTS is a small,
batch-one autoregressive workload; accelerator launch, synchronization, and
host/device transfer overhead can dominate. The larger 24-layer models may
change that balance, so CPU/GPU and INT8/native-precision combinations must be
measured rather than inferred.

## Selection gates

A replacement backend must produce valid, intelligible audio without severe
artifacts before performance ranking; maximum subjective fidelity is not the
primary objective. Where the selected engine supports meaningful speed, memory,
and quality profiles, preserve that choice for users instead of imposing one
quality level. The backend must also demonstrate genuine streaming, bounded
backpressure, prompt cancellation, deterministic seeded operation where
claimed, repeatable model/voice loading, and clean process shutdown.

Selection requires verified real synthesis on Windows, macOS, and Linux. The
scorecard includes final bundled executable and companion-library bytes,
installed runtime bytes, cold and warm resident memory, accelerator memory,
cache growth, native dependency provenance, maintenance activity, and the cost
of tracking upstream model-format changes. A smaller or faster engine can beat a
higher-fidelity engine when both clear the intelligibility floor; users should
retain model/precision quality choices where the chosen runtime can offer them
reliably.
