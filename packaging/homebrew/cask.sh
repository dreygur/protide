#!/usr/bin/env bash
# Renders Casks/protide.rb from the checksums GitHub computed for the release
# .dmg and Linux .tar.gz of the workspace version. CI does this on every
# release; run it by hand only if that job failed, then commit the cask.
# Needs an authenticated `gh`.
#
#   packaging/homebrew/cask.sh -> Casks/protide.rb
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$SCRIPT_DIR/../.."
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
TAG="v$VERSION"

digest() {
    gh api "repos/dreygur/protide/releases/tags/$TAG" \
        --jq ".assets[] | select(.name == \"protide-$TAG-$1\") | .digest | ltrimstr(\"sha256:\")"
}

SUM_MACOS="$(digest macos-arm64.dmg)"
SUM_LINUX="$(digest x86_64-linux.tar.gz)"
if [[ -z "$SUM_MACOS" || -z "$SUM_LINUX" ]]; then
    echo "missing asset digest for $TAG" >&2
    exit 1
fi

mkdir -p "$ROOT/Casks"
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHA256_MACOS@/$SUM_MACOS/g" -e "s/@SHA256_LINUX@/$SUM_LINUX/g" \
    "$SCRIPT_DIR/protide.rb.in" >"$ROOT/Casks/protide.rb"
echo "Casks/protide.rb: $VERSION (macos $SUM_MACOS, linux $SUM_LINUX)"
