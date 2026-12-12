UtterPipe Pocket TTS 0.3.1 lets hosts install the curated voices over the
protocol.

- The voices catalog lists the 16 pinned curated voices as `available`
  until they're installed, each with its download size, license and
  `voice` patch.
- Selecting one that isn't installed makes `prepare` download it (verified
  against its pinned size and SHA-256), import it with its provenance and
  prepare it, along with the model if that is missing too. Its license is
  listed in the plan; CC BY and CC BY-NC voices must be accepted.

Nothing else changes: the model, audio and protocol major 2 are the same as
0.3.0. Linux arm64 still isn't built. Release binaries and tags remain
unsigned, with SHA-256 files published beside every archive.
