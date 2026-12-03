#!/usr/bin/env bash
# Reproduce verification on Linux x86_64, with Rust 1.85.1 or compatible newer Rust.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
logs="${BLITZ_VERIFY_DIR:-verification/recovery-rerun}"
mkdir -p "$logs"
run() {
    local name="$1"; shift
    printf '\n== %s ==\n' "$name"
    { printf '+ '; printf '%q ' "$@"; printf '\n'; "$@"; } 2>&1 | tee "$logs/$name.log"
}
if [[ -f "$HOME/.cargo/env" ]]; then source "$HOME/.cargo/env"; fi
if [[ -d /tmp/blitz-toolchain/bin ]]; then export PATH="/tmp/blitz-toolchain/bin:$PATH"; fi
run environment uname -a
run cargo-version cargo --version
run rustc-version rustc --version
if [[ "$(uname -s)" != Linux || "$(uname -m)" != x86_64 ]]; then
    echo 'Full native and ARM64-VM acceptance requires a Linux x86_64 host.' >&2
    exit 1
fi
run check cargo check --locked --offline
run scalar-native cargo test --locked --offline --test native conditional_static_reference_provenance -- --test-threads=1
run scalar-cross-backend cargo test --locked --offline --test inference conditional_static_scalar_returns_cross_backend -- --test-threads=1
run reconstructed-cross-backend cargo test --locked --offline --test inference reconstructed_static_conditional_forwarding -- --test-threads=1
run lib cargo test --locked --offline --lib -- --test-threads=1
for suite in casts cli compound differential graph inference ir native; do
    run "suite-$suite" cargo test --locked --offline --test "$suite" -- --test-threads=1
done
run release cargo build --locked --release --offline
run version target/release/blitz --version
printf '\nVerification commands completed. Review logs and actual test counts before promoting any release.\n'
