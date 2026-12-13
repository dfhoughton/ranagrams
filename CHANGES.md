# Change Log

## 2.0.1 *2026-12-13*
* no user-facing changes; this release exists to ship the new automated Homebrew bottling pipeline
* added a `Release` GitHub Actions workflow (`.github/workflows/release.yml`) that, on a version tag push, builds Homebrew bottles for macOS (arm64 and x86_64) and Linux (x86_64), attaches them to the GitHub release, and updates `Formula/ranagrams.rb` in the `dfhoughton/homebrew-tap` tap automatically (via the `HOMEBREW_TAP_TOKEN` secret)
* added a CI workflow (`.github/workflows/ci.yml`): fmt, clippy `-D warnings`, tests, release build on Linux/macOS/Windows with stable and MSRV toolchains
* added a homebrew tap to the Installation section of the README; created the initial `Formula/ranagrams.rb` in `dfhoughton/homebrew-tap`
* removed redundant `homepage` from `Cargo.toml`; code formatted with `cargo fmt`

## 2.0 *2026-11-21*
* edition 2024, MSRV 1.85
* clap 2 -> clap 4 (derive API); typed options parsed by clap itself
* rand 0.7 -> 0.9, dirs 2 -> 6, added parking_lot for lock-free-of-poisoning locks
* dropped unused `mpmc` dependency; `num_cpus` replaced by `std::thread::available_parallelism`
* trie nodes now store sorted `(index, child)` pairs instead of a sparse array:
  the dictionary trie is ~60% smaller (34.9 MB -> 13.4 MB for the bundled
  English list) and peak memory during startup dropped by ~18 MB
* the `Trie` cache is shared between clones (`Arc<RwLock<..>>`) instead of being
  deep-copied
* replaced the base-10 "odometer" cache hash with a 128-bit polynomial hash and
  made `CharCount` equality verify the full counts, fixing the theoretical
  mod-10 collision bug (and the 38-character alphabet limit) noted in the
  old long help
* `main.rs` is a thin wrapper; application logic moved to `ranagrams::app` and
  errors are returned as `Result` instead of `process::exit` deep in the code
* fixed out-of-bounds risk in `CharCount::add` (`i > len` -> `i >= len`)
* release profile: `lto = "fat"`, `codegen-units = 1`, `strip = "symbols"`
  (binary ~751 KB vs ~1031 KB before)
* real unit and integration tests (37 total), including regression tests
  against the bundled word list; clippy-clean
* `Cargo.lock` is now committed (this is a binary crate)

## 1.0 *2020-11-22*
* fixing deprecation warning in CLI code
* upgraded some dependencies
* added sample word list to repository
* declaring this stable
## 0.2.4
* changing deprecated `std::env::home_dir` to `dirs::home_dir`
* improved the efficiency of --strict and --prove
* added optimization step so anagram discovery uses a trie containing only words embeddable in the given phrase
## 0.2.3
* changed dependency versions
