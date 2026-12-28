#!/usr/bin/env bash
set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
target_root="${repo_root}/target"

if [[ ! -f "${repo_root}/Cargo.toml" || ! -d "${target_root}" ]]; then
  echo "Run this script from an ExoMotion checkout with a target directory." >&2
  exit 2
fi

case "${1:-}" in
  ""|--dry-run) ;;
  *) echo "Usage: $0 [--dry-run]" >&2; exit 2 ;;
esac

if [[ "${1:-}" == "--dry-run" ]]; then
  dry_run=1
else
  dry_run=
fi
while IFS= read -r -d '' cache; do
  resolved="$(realpath -- "${cache}")"
  parent="$(dirname -- "${resolved}")"
  if [[ "${parent}" != "${target_root}" && "${parent}" != "${target_root}"/* ]]; then
    echo "Refusing path outside target/: ${resolved}" >&2
    exit 3
  fi
  if [[ "${resolved}" == "${target_root}/dist"* ]]; then
    echo "Refusing to remove packaged files: ${resolved}" >&2
    exit 3
  fi
  echo "${dry_run:+would remove }${resolved}"
  if [[ -z "${dry_run}" ]]; then
    python3 - "${resolved}" "${target_root}" <<'PY'
from pathlib import Path
import shutil
import sys
cache = Path(sys.argv[1]).resolve()
root = Path(sys.argv[2]).resolve()
if root not in cache.parents or cache == root or cache.name != "debug":
    raise SystemExit(f"refusing unsafe cache path: {cache}")
shutil.rmtree(cache)
PY
  fi
done < <(find "${target_root}" -mindepth 1 -maxdepth 3 -type d -name debug -print0)
