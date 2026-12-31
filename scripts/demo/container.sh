#!/usr/bin/env bash
# Runs inside the VHS container. scripts/record_demo.sh starts it.
set -euo pipefail

if compgen -c | grep -qE '^python[0-9.]*$'; then
    echo 'The container has Python, so the "without Python" part would be wrong.' >&2
    exit 1
fi

mkdir -p /tmp/demo /tmp/home
cp /demo/split.py /tmp/demo/
cat > /tmp/demo-environment <<'ENVIRONMENT'
export HOME=/tmp/home LANG=C.UTF-8 LC_ALL=C.UTF-8
export PS1='\[\e[33m\]$\[\e[0m\] ' PS2='> '
unset PROMPT_COMMAND NO_COLOR
alias ls='ls -1'
set -E
trap 'printf "%s\n" "$BASH_COMMAND" >> /out/failed' ERR
cd /tmp/demo
clear
ENVIRONMENT

# VHS types text exactly as it is written, so put in the platform here.
sed "s/\$TARGET/$TARGET/" /demo/demo.tape > /tmp/demo.tape
VHS_NO_SANDBOX=1 vhs --quiet /tmp/demo.tape

if [[ -e /out/failed || ! -e /out/complete ]]; then
    echo 'A command in the recording failed:' >&2
    cat /out/failed >&2 2>/dev/null || echo '(the recording did not reach its end)' >&2
    exit 1
fi

ffmpeg -hide_banner -loglevel error -y -i /out/kipferl-demo.raw.mp4 \
    -an -c:v libx264 -preset medium -crf 20 -pix_fmt yuv420p \
    -movflags +faststart /out/kipferl-demo.mp4
# Small grey pictures, from which chapters.py finds the cleared screens.
ffmpeg -hide_banner -loglevel error -y -i /out/kipferl-demo.mp4 \
    -vf 'scale=64:40:flags=area,format=gray' -f rawvideo /out/frames.gray
ffprobe -v error -select_streams v:0 -show_entries stream=r_frame_rate \
    -of default=nokey=1:noprint_wrappers=1 /out/kipferl-demo.mp4 > /out/rate
