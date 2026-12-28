#!/usr/bin/env bash
# Optional host-side supervision for isolated tests and build workers.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
base="$root/target/health"
bin="$base/memcordon/debug/memcordon"
if [[ ${1:-} == build ]]; then
    [[ $# == 2 ]] || { echo "Usage: $0 build /path/to/memcordon-0.4.1" >&2; exit 2; }
    CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --locked \
        --manifest-path "$2/Cargo.toml" --target-dir "$base/memcordon" \
        --jobs 2 --package memcordon@0.4.1 --bin memcordon
    exit
fi
if [[ ! -x $bin ]]; then
    bin="$(command -v memcordon || true)"
    [[ -x $bin ]] || { echo "Install memcordon or use $0 build /path/to/memcordon-0.4.1" >&2; exit 2; }
fi
case ${1:-doctor} in
    doctor) exec "$bin" doctor --json ;;
    plan) shift; exec "$bin" plan "$@" ;;
    run)
        shift
        if [[ $# -lt 3 || $1 != +* || $2 != -- ]]; then
            echo "Usage: $0 run +2GiB -- command [args...]" >&2
            exit 2
        fi
        mkdir -p "$base"
        report="$base/report-$$.json"
        echo "MemCordon report: $report" >&2
        exec "$bin" --report "$report" --summary --wait-for workload "$@"
        ;;
    *) echo "Usage: $0 {build|doctor|plan|run}" >&2; exit 2 ;;
esac
