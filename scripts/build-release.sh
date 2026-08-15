#!/usr/bin/env bash
set -euo pipefail

readonly source_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)"
release_rustflags="--remap-path-prefix=${source_root}=/build/src"

if [[ -n "${HOME:-}" ]]; then
  release_rustflags+=" --remap-path-prefix=${HOME}=/build/home"
fi
if [[ -n "${RUSTFLAGS:-}" ]]; then
  release_rustflags+=" ${RUSTFLAGS}"
fi

cd "$source_root"
RUSTFLAGS="$release_rustflags" cargo build --release --locked
