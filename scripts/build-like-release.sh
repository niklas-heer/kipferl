#!/usr/bin/env bash
# Build the static Linux files the way CI and the release do: Ubuntu 24.04 and
# musl-gcc. Files from another C compiler differ in size, speed and the last
# digits of some math functions, so measure and compare these.
#
#   mise run build-like-release [CARGO ARGUMENTS]
#
# Without arguments it builds the runtime and the loader. Examples:
#   mise run build-like-release -p kipferl-runtime --no-default-features
#   mise run build-like-release -p kipferl-cli
set -euo pipefail
cd "$(dirname "$0")/.."

root=$PWD
target="$(uname -m)-unknown-linux-musl"
output="${KIPFERL_LIKE_RELEASE_DIR:-$root/target/like-release}"
registry="${CARGO_HOME:-$HOME/.cargo}/registry"
image=kipferl-like-release
engine=$(command -v podman || command -v docker) || {
  echo "build-like-release needs podman or docker" >&2
  exit 1
}

rustup target add "$target"
toolchain=$(rustc --print sysroot)
mkdir -p "$output" "$registry"

"$engine" build --quiet --tag "$image" - >/dev/null <<'CONTAINERFILE'
FROM docker.io/library/ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -y -qq build-essential ca-certificates musl-tools python3 >/dev/null
CONTAINERFILE

if [[ $# -eq 0 ]]; then
  set -- -p kipferl-runtime -p kipferl-loader
fi
user=()
if [[ "$engine" == *docker ]]; then
  user=(--user "$(id -u):$(id -g)")
fi
"$engine" run --rm "${user[@]}" \
  --volume "$root:$root" --volume "$output:$output" \
  --volume "$toolchain:/rust:ro" --volume "$registry:/cargo/registry" \
  --workdir "$root" \
  --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR="$output" --env CC=musl-gcc \
  --env PATH=/rust/bin:/usr/bin:/bin \
  "$image" \
  cargo build --locked --release --config .cargo/release.toml --target "$target" "$@"
echo "Built files: $output/$target/release"
