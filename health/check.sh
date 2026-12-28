#!/usr/bin/env bash
# Exercise the Linux pressure sampler inside disposable cgroups.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
if [[ $(uname -s) != Linux ]]; then
    echo "This cgroup v2 check requires Linux." >&2
    exit 2
fi
export CARGO_TARGET_DIR="$PWD/target/health/probe"
cargo build --locked -p exomotion-health --example probe
probe="$CARGO_TARGET_DIR/debug/examples/probe"
"$probe"
for mib in 512 128 64; do
    bash health/memcordon.sh run "+${mib}MiB" -- "$probe" "$((mib * 1024 * 1024))"
done
