# adpcm-rs

A small learning project porting the classic 4-bit IMA/DVI ADPCM codec from C to
Rust.

## What Works

- Cargo crate with a library (`src/lib.rs`) and CLI (`src/main.rs`).
- `adpcm_rs::encode` and `adpcm_rs::decode` implement the 4-bit IMA/DVI ADPCM
  codec (high-nibble-first streaming order) matching `vendor/adpcm/adpcm.c` bit
  for bit.
- CLI tool using `hound` reads a 16-bit signed mono PCM WAV, encodes and decodes
  it, writes the result to a new WAV, and prints the SNR in dB.
- Bit-for-bit comparison tests against the C reference in
  `tests/ffi_compare.rs` covering silence, sine wave, full-scale square wave,
  odd length, empty input, and nonzero initial state. All `unsafe` code is
  confined to the two FFI wrappers in that test file; the library and CLI both
  enforce `#![forbid(unsafe_code)]`.
- GitHub Actions workflow (`.github/workflows/ci.yml`) running
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test`.

## Commands

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- input.wav output.wav
```

## C Reference Attribution

`vendor/adpcm/adpcm.c` and `vendor/adpcm/adpcm.h` are Copyright 1992 by
Stichting Mathematisch Centrum, Amsterdam, The Netherlands (Jack Jansen, CWI),
taken from `embecosm/mibench`. See `vendor/adpcm/ATTRIBUTION.md` for the full
notice and license terms.
