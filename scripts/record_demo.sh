#!/usr/bin/env bash
# Record the video on kipferl.dev from demo.tape. All output in it is real.
# Usage: scripts/record_demo.sh PATH_TO_KIPFERL
# Needs Podman or Docker, and python3. The recording runs in a Linux container,
# so PATH_TO_KIPFERL is a Linux executable, also on a Mac.
set -euo pipefail

# VHS 2.0.1 for x86_64 and ARM64. It brings the browser, FFmpeg and the font.
image=ghcr.io/charmbracelet/vhs@sha256:fa3ee7d3a83ff04336b62cb9071ba81ad6a8ef3f55942d15b3d3cc40252b961c

repo_root=$(cd "$(dirname "$0")/.." && pwd)
kipferl=${1:-${KIPFERL_DEMO_CLI:-}}
if [[ ! -f "$kipferl" ]]; then
    echo "Usage: $0 PATH_TO_KIPFERL (a Linux executable from a release)" >&2
    exit 1
fi
kipferl=$(cd "$(dirname "$kipferl")" && pwd)/$(basename "$kipferl")

engine=${KIPFERL_DEMO_ENGINE:-}
if [[ -z "$engine" ]]; then
    engine=$(command -v podman || command -v docker) || {
        echo 'Install Podman or Docker first.' >&2
        exit 1
    }
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/kipferl-demo.XXXXXX")
finish() {
    status=$?
    if ((status == 0)); then rm -rf "$work"; else echo "The files of this try are in $work" >&2; fi
}
trap finish EXIT

# The recording needs no network: this proves that nothing is downloaded in it.
run=("$engine" run --rm --network none --security-opt label=disable
    -v "$kipferl:/usr/local/bin/kipferl:ro"
    -v "$repo_root/demo.tape:/demo/demo.tape:ro"
    -v "$repo_root/scripts/demo/split.py:/demo/split.py:ro"
    -v "$repo_root/scripts/demo/container.sh:/demo/container.sh:ro"
    -v "$work:/out")

"$engine" image inspect "$image" >/dev/null 2>&1 || "$engine" pull "$image"
version=$("${run[@]}" -e NO_COLOR=1 --entrypoint kipferl "$image" --version |
    grep -oE '[0-9]+\.[0-9]+\.[0-9]+[^[:space:]]*' | head -n 1)
[[ -n "$version" ]] || { echo "$kipferl does not tell its version." >&2; exit 1; }
case $("${run[@]}" --entrypoint uname "$image" -m) in
    x86_64) target=linux-x86_64 ;;
    aarch64) target=linux-aarch64 ;;
    *) echo 'Kipferl has no executable for this processor.' >&2; exit 1 ;;
esac

echo "Recording Kipferl $version for $target. This takes about a minute."
"${run[@]}" -e "TARGET=$target" --entrypoint bash "$image" /demo/container.sh
poster=$(python3 "$repo_root/scripts/demo/chapters.py" "$repo_root/demo.tape" "$work" "$version")
"${run[@]}" --entrypoint ffmpeg "$image" -hide_banner -loglevel error -y \
    -ss "$poster" -i /out/kipferl-demo.mp4 -frames:v 1 \
    -c:v libwebp -quality 90 /out/kipferl-demo.webp

size=$(wc -c < "$work/kipferl-demo.mp4")
((size < 1000000)) || { echo "The video has $size bytes. The limit is 1 MB." >&2; exit 1; }

# Replace the published files only after everything worked.
mkdir -p "$repo_root/website/public/demos"
for name in kipferl-demo.mp4 kipferl-demo.webp kipferl-demo.json; do
    cat "$work/$name" > "$repo_root/website/public/demos/$name"
done
cat "$repo_root/website/public/demos/kipferl-demo.json"
