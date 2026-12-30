#!/usr/bin/env bash
# Write THIRD-PARTY-NOTICES beside the already-built release programs.
# The license texts come from the locked crate sources and from the Rust
# toolchain that built the programs.

set -euo pipefail

[[ $# -eq 1 && -x "$1/aros-release" ]] || {
    printf 'usage: %s <directory of the built release programs>\n' "$0" >&2
    exit 2
}
bin_dir=$1
root=$(unset CDPATH; cd -- "$(dirname -- "$0")/../.." && pwd -P)
vendor=$(mktemp -d "${TMPDIR:-/tmp}/aros-tools-vendor.XXXXXX")
trap 'rm -rf -- "$vendor"' EXIT

cargo vendor --quiet --locked --versioned-dirs \
    --manifest-path "$root/Cargo.toml" "$vendor/crates" >/dev/null
rm -f -- "$bin_dir/THIRD-PARTY-NOTICES"
"$bin_dir/aros-release" notices \
    --repository-root "$root" \
    --vendor-dir "$vendor/crates" \
    --rust-sysroot "$(cd "$root" && rustc --print sysroot)" \
    --bin-dir "$bin_dir"
