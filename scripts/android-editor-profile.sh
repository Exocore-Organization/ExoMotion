#!/usr/bin/env bash
# Passive profiling only. Keep the project open and edit it during the capture.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
duration=${1:-1800}
[[ $duration =~ ^[1-9][0-9]{0,4}$ ]] || { echo "Expected duration in seconds" >&2; exit 2; }
case ${2:-release} in
    release) package=org.exocore.exomotion ;;
    debug) package=org.exocore.exomotion.debug ;;
    *) echo "Choose release or debug" >&2; exit 2 ;;
esac
device() { timeout 15s adb "$@"; }
device get-state >/dev/null
pid=$(device shell pidof -s "$package" | tr -d '\r') || { echo "Open $package first" >&2; exit 1; }
[[ $pid =~ ^[0-9]+$ ]] || exit 1
mkdir -p target
out=$(mktemp -d target/android-profile.XXXXXXXX)
echo "Recording $package for $duration seconds in $out"
device shell getprop ro.product.cpu.abilist > "$out/abis.txt"
device shell getprop ro.build.version.sdk > "$out/sdk.txt"
device shell dumpsys gfxinfo "$package" framestats > "$out/start.txt"
printf 'seconds\tpss_kib\trss_kib\n' > "$out/memory.tsv"
# Restrict the event query to this run and this package. Collect on early exit too.
started=$(device shell date +%s | tr -d '\r')
[[ $started =~ ^[0-9]+$ ]] || exit 1
finish() {
    local status=$?
    trap - EXIT
    set +e
    device shell dumpsys gfxinfo "$package" framestats > "$out/end.txt"
    device logcat -d -b events -v epoch -s am_anr am_crash |
        awk -v pkg="$package" -v start="$started" '$1+0 >= start && index($0, pkg)' > "$out/events.txt"
    if (( PIPESTATUS[0] != 0 )); then
        echo "Could not read Android events" | tee "$out/events-error.txt" >&2
    fi
    awk 'NR>1 {
        if ($2 ~ /^[0-9]+$/ && $2>p) p=$2
        if ($3 ~ /^[0-9]+$/ && $3>r) r=$3
    } END {
        print NR-1, "memory samples"
        print "Peak sampled PSS (KiB)", p ? p : "unavailable"
        print "Peak sampled RSS (KiB)", r ? r : "unavailable"
    }' "$out/memory.tsv" | tee "$out/summary.txt"
    if [[ -s "$out/events.txt" ]]; then
        echo "Check $out/events.txt for ANR or crash events" >&2
        status=1
    fi
    exit "$status"
}
trap finish EXIT
start=$SECONDS
while :; do
    elapsed=$((SECONDS-start))
    live=$(device shell pidof -s "$package" | tr -d '\r') || live=gone
    [[ $live == "$pid" ]] || { echo "Process changed after $elapsed seconds" | tee "$out/interrupted.txt"; exit 1; }
    device shell dumpsys meminfo "$pid" > "$out/memory-$elapsed.txt"
    # Recent Android versions print TOTAL PSS and TOTAL RSS on one line.
    # Older versions expose only PSS in the first numeric column of TOTAL.
    awk -v sec="$elapsed" '
        $1=="TOTAL" && $2 ~ /^[0-9]+$/ {p=$2}
        {for (i=1; i<NF; i++) if ($i=="TOTAL") {
            if ($(i+1)=="PSS:") p=$(i+2)
            if ($(i+1)=="RSS:") r=$(i+2)
        }}
        END {printf "%d\t%s\t%s\n", sec, p ? p : "-", r ? r : "-"}
    ' "$out/memory-$elapsed.txt" >> "$out/memory.tsv"
    device shell dumpsys cpuinfo | grep -F "$package" >> "$out/cpu.txt" || true
    left=$((duration-(SECONDS-start)))
    (( left > 0 )) || break
    sleep "$((left < 10 ? left : 10))"
done
