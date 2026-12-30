#!/usr/bin/env bash
# Build what the gate tests into target/gate: full, core and kipferl.
#
# The CLI embeds the runtimes and the loader of built apps from crates/kipferl-cli/assets, and those files are committed. This
# script works in a copy of the tree, so the CLI contains what this source builds and the committed files stay as they are.
set -euo pipefail
cd "$(dirname "$0")/.."
gate=$PWD/target/gate
mkdir -p "$gate"
rm -f "$gate"/{full,core,loader,kipferl} # a failed build must not leave the last one behind
git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' path; do
  if [[ -e $path ]]; then printf '%s\0' "$path"; fi
done >"$gate/files"
rm -rf "$gate/source" # rsync keeps the timestamps, so Cargo still rebuilds only what changed
rsync --archive --from0 --files-from="$gate/files" ./ "$gate/source/"

export CARGO_TARGET_DIR=$gate/build CARGO_PROFILE_DEV_DEBUG=0
cd "$gate/source"
build() { # output, cargo arguments
  cargo build --locked --quiet "${@:3}"
  install -m 755 "$gate/build/debug/$1" "$gate/$2"
}
build pocketpy-kipferl core -p kipferl-runtime --no-default-features
build pocketpy-kipferl full -p kipferl-runtime
build kipferl-loader loader -p kipferl-loader
suffix=$(uname -s | sed 's/Darwin/macos/; s/Linux/linux/')-$(uname -m | sed 's/arm64/aarch64/')
install -m 755 "$gate/full" "crates/kipferl-cli/assets/pocketpy-kipferl-$suffix"
install -m 755 "$gate/core" "crates/kipferl-cli/assets/pocketpy-kipferl-core-$suffix"
install -m 755 "$gate/loader" "crates/kipferl-cli/assets/kipferl-loader-$suffix"
# Every case unpacks or packs a runtime. Without optimization that takes most of the time. Debug assertions stay on.
build kipferl kipferl -p kipferl-cli --config profile.dev.opt-level=1
# A debug CLI prefers the files in its source tree to the ones that it embeds. The published CLI has no source tree.
rm -r "$gate/source/crates/kipferl-cli/assets"
echo "built $gate/{full,core,kipferl}"
