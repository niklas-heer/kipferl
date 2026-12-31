#!/bin/bash
# Compare the vendored PocketPy version with the newest upstream release.
#
# Usage: ./scripts/check-pocketpy-version.sh [--update]
#
# Exit codes:
#   0  the vendored version is current, or --update finished
#   1  a newer version is available (without --update)
#   2  the check or the update failed: wrong usage, no answer from GitHub, an
#      answer without a version, a failed download, or a patch that does not apply
#
# GH_TOKEN or GITHUB_TOKEN, when set, authenticates the API request and avoids
# the low rate limit for anonymous requests. When GITHUB_OUTPUT is set, a
# finished check writes `current`, `latest` and `update_available` to it.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
VERSION_FILE="$PROJECT_ROOT/pocketpy/POCKETPY_VERSION"
VENDOR_DIR="$PROJECT_ROOT/pocketpy/vendor"
API_URL="https://api.github.com/repos/pocketpy/pocketpy/releases/latest"
DOWNLOAD_URL="https://github.com/pocketpy/pocketpy/releases/download"
VERSION_PATTERN='^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$'

fail() {
    echo "error: $*" >&2
    exit 2
}
# Exit code 1 has a meaning of its own, so no unexpected error may use it.
trap 'fail "line $LINENO failed"' ERR

# Succeeds when version $1 is newer than version $2. Both match VERSION_PATTERN.
is_newer() {
    local -a new old
    local i
    IFS=. read -r -a new <<<"$1"
    IFS=. read -r -a old <<<"$2"
    for i in 0 1 2; do
        if ((new[i] != old[i])); then
            ((new[i] > old[i]))
            return
        fi
    done
    return 1
}

fetch_latest_release() {
    local -a options=(--fail --silent --show-error --location --retry 3 --max-time 60
        --header "Accept: application/vnd.github+json")
    local token="${GH_TOKEN:-${GITHUB_TOKEN:-}}"
    if [ -n "$token" ]; then
        # From standard input, so that the token is not in the process list.
        curl "${options[@]}" --header @- "$API_URL" <<<"Authorization: Bearer $token"
    else
        curl "${options[@]}" "$API_URL"
    fi
}

UPDATE=false
case "$#:${1:-}" in
    0:) ;;
    1:--update) UPDATE=true ;;
    *) fail "usage: $0 [--update]" ;;
esac

[ -f "$VERSION_FILE" ] || fail "$VERSION_FILE is missing"
CURRENT_VERSION="$(tr -d '[:space:]' <"$VERSION_FILE")"
[[ "$CURRENT_VERSION" =~ $VERSION_PATTERN ]] ||
    fail "$VERSION_FILE does not contain a version: '$CURRENT_VERSION'"
echo "Current PocketPy version: $CURRENT_VERSION"

RELEASE="$(fetch_latest_release)" || fail "GitHub did not return the latest PocketPy release"
TAG="$(python3 -c '
import json, sys
tag = json.load(sys.stdin).get("tag_name")
print(tag if isinstance(tag, str) else "")
' <<<"$RELEASE" 2>/dev/null)" || fail "the answer of GitHub is not a release"
LATEST_VERSION="${TAG#v}"
[[ "$LATEST_VERSION" =~ $VERSION_PATTERN ]] ||
    fail "the latest PocketPy release has no version as its tag: $(printf %q "$TAG")"
echo "Latest PocketPy version: $LATEST_VERSION"

if is_newer "$LATEST_VERSION" "$CURRENT_VERSION"; then
    UPDATE_AVAILABLE=true
else
    UPDATE_AVAILABLE=false
fi

if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
        echo "current=$CURRENT_VERSION"
        echo "latest=$LATEST_VERSION"
        echo "update_available=$UPDATE_AVAILABLE"
    } >>"$GITHUB_OUTPUT"
fi

if [ "$UPDATE_AVAILABLE" = false ]; then
    echo "No newer version is available."
    exit 0
fi

echo "New version available: $LATEST_VERSION (current: $CURRENT_VERSION)"
if [ "$UPDATE" = false ]; then
    echo "Run with --update to download the new version."
    exit 1
fi

# Download next to the vendored files and check everything before replacing any.
STAGING="$(mktemp -d "$PROJECT_ROOT/pocketpy/.update.XXXXXX")" || fail "cannot create a staging directory"
trap 'rm -rf "$STAGING"' EXIT
echo "Downloading PocketPy v$LATEST_VERSION..."
for file in pocketpy.c pocketpy.h; do
    curl --fail --silent --show-error --location --retry 3 --max-time 300 \
        --output "$STAGING/$file" "$DOWNLOAD_URL/v$LATEST_VERSION/$file" ||
        fail "cannot download $file; the vendored files are unchanged"
done
grep -Eq "^#define PK_VERSION[[:space:]]+\"${LATEST_VERSION//./\\.}\"" "$STAGING/pocketpy.h" ||
    fail "the downloaded pocketpy.h is not version $LATEST_VERSION; the vendored files are unchanged"
grep -q '^#include "pocketpy.h"' "$STAGING/pocketpy.c" ||
    fail "the downloaded pocketpy.c is not PocketPy source; the vendored files are unchanged"

mv "$STAGING/pocketpy.c" "$STAGING/pocketpy.h" "$VENDOR_DIR/"
echo "$LATEST_VERSION" >"$VERSION_FILE"

echo "Applying Kipferl PocketPy patchset..."
"$PROJECT_ROOT/scripts/apply-pocketpy-patches.sh" ||
    fail "PocketPy v$LATEST_VERSION is in place, but not every patch applies; see pocketpy/README.md"

echo "Updated to v$LATEST_VERSION"
echo "Continue with the update steps in pocketpy/README.md."
