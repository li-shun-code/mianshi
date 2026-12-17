#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUTPUT_DIR="${1:-$REPO_ROOT/src-tauri/resources/hermes-runtime}"
HERMES_VERSION="${HERMES_VERSION:-}"

if ! command -v uv >/dev/null 2>&1; then
  echo "[ls-agent] ERROR: uv is required to bundle offline Hermes runtime." >&2
  exit 1
fi

mkdir -p "$OUTPUT_DIR/python"
export UV_PYTHON_INSTALL_DIR="$OUTPUT_DIR/python"
uv python install 3.11
uv venv "$OUTPUT_DIR/venv" --python 3.11 --relocatable

PKG_SPEC="hermes-agent[acp]"
if [[ -n "$HERMES_VERSION" ]]; then
  PKG_SPEC="hermes-agent[acp]==${HERMES_VERSION}"
fi

uv pip install --python "$OUTPUT_DIR/venv/bin/python" "$PKG_SPEC"
echo "[ls-agent] Offline Hermes runtime ready at $OUTPUT_DIR"
