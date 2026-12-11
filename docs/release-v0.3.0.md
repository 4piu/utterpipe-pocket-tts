UtterPipe Pocket TTS 0.3.0 speaks UtterPipe protocol major 2 and runs on the
upstream `ptts` 0.8 runtime.

Highlights:

- protocol major 2: up to four syntheses at once, each with its own KV cache
  and decoder state;
- upstream `ptts` 0.8.0 and `xn` 0.2.15 replace the `4piu/xn-ptts` fork; the
  same April 2026 English model, now about a third faster (real-time factor
  0.23 → 0.16 on Linux x64), with warm memory around 465 MB.

Linux arm64 isn't built yet: the upstream matrix-multiply crate
(`xn-gemm-f16` 0.20.2) doesn't compile for `aarch64-unknown-linux-gnu`.

Models prepared by 0.2.0 keep working without being prepared again. Audio
is not sample-identical to 0.2.0; it passes the same acoustic release gate.
Hosts that only speak protocol major 1 need updating. Release binaries
and tags remain unsigned, with SHA-256 files published beside every archive.
