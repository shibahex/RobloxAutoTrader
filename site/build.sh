#!/usr/bin/env sh
# Builds the page (Rust -> WebAssembly) and the server that carries it inside:
#   target/release/tradebot-site
# Needs: cargo, rustc with the wasm32-unknown-unknown target, trunk,
# wasm-bindgen-cli 0.2.130 and binaryen (nix develop gives you all of them).
set -e
cd "$(dirname "$0")"
(cd web && trunk build --release)
cargo build --release -p tradebot-site
echo "Built target/release/tradebot-site"
