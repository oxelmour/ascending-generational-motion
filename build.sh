#!/bin/sh
set -e
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --target wasm32-unknown-unknown
mkdir -p pkg
cp target/wasm32-unknown-unknown/release/ascending_generational_motion.wasm pkg/ascension.wasm
ls -lh pkg/ascension.wasm
