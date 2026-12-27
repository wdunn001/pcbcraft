# Simulation engine trial

Throwaway code for #1125. It must not be merged, and it decides nothing about
licences, model files or how the source would be taken.

    ./prepare.sh
    cargo test --release --no-fail-fast -- --nocapture

The browser test needs a `wasm-bindgen-test-runner` of the same version as
`wasm-bindgen` in `Cargo.lock`, a headless browser and its driver:

    CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner \
    CHROMEDRIVER=/path/to/chromedriver \
    cargo test --release --target wasm32-unknown-unknown --test browser

Some tests are expected to fail: they record what an engine cannot read.

This is a workspace of its own, so the repository build and CI do not see it.
The `bsim` feature (on by default) builds the BSIM3 and BSIM4 MOSFET models of
`dune-core`; the BSIM4 files are ECL-2.0, allowed for that crate in `deny.toml`.
`--no-default-features --features dune,sindr` builds without them.
