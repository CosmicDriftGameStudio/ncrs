#!/usr/bin/env bash
# Downloads the model of the built-in AI provider into a folder, checked against
# its pinned size and checksum. The app asks before it downloads the model
# itself; this script is for CI and for the tests.
#
# The same pin is in crates/ncrs-ai/src/model_file.rs (LOCAL_MODEL). Change
# both together.
#
# Usage: scripts/fetch-ai-model.sh <dest-dir>
set -euo pipefail

NAME="Qwen3.5-4B-Q4_K_M.gguf"
# Pinned to a revision of the Hugging Face repository, so the file cannot change.
URL="https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/$NAME"
SIZE=2740937888
SHA256="00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4"

if [[ "$#" -ne 1 ]]; then
  echo "usage: $0 <dest-dir>" >&2
  exit 2
fi
dest="$1"

if command -v sha256sum >/dev/null 2>&1; then
  sha256() { sha256sum "$1" | cut -d' ' -f1; }
else
  sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi
size_of() { wc -c < "$1" | tr -d ' '; }

# A copy already in the folder is kept when it is the right file.
if [[ -f "$dest/$NAME" ]] && [[ "$(size_of "$dest/$NAME")" = "$SIZE" ]] \
  && [[ "$(sha256 "$dest/$NAME")" = "$SHA256" ]]; then
  echo "$NAME is already in $dest"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "$dest"
# Hugging Face answers 429 when several CI jobs ask at once; curl waits as long as
# its Retry-After says, else doubles the pause. --retry-all-errors: a connection
# that breaks in the middle of the transfer is not transient to curl, and no
# cached copy stands in for a failed download any more.
curl --proto '=https' --fail --silent --show-error --location \
  --retry 6 --retry-all-errors --retry-max-time 600 \
  --max-filesize "$SIZE" \
  --output "$work/$NAME" \
  "$URL"
if [[ "$(size_of "$work/$NAME")" != "$SIZE" ]]; then
  echo "size mismatch for $NAME: expected $SIZE, got $(size_of "$work/$NAME")" >&2
  exit 1
fi
actual="$(sha256 "$work/$NAME")"
if [[ "$actual" != "$SHA256" ]]; then
  echo "checksum mismatch for $NAME: expected $SHA256, got $actual" >&2
  exit 1
fi
mv "$work/$NAME" "$dest/$NAME"
