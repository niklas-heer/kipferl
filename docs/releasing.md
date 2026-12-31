# Release Kipferl

A release has three parts: a pull request that prepares it, a tag that publishes
it, and some steps by hand afterwards. The
[Release workflow](../.github/workflows/release.yml) builds everything for four
targets: `macos-aarch64`, `macos-x86_64`, `linux-x86_64` and `linux-aarch64`.

## 1. Prepare the pull request

- [ ] Set the new version in `VERSION`, `Cargo.toml` (`[workspace.package]`) and
      `Cargo.lock`. `python3 scripts/check_release_version.py` compares them.
- [ ] Write the entry in `CHANGELOG.md` and the text of the release page in
      `.github/release-notes/v<VERSION>.md`. Say what a user has to change. Without
      that file, the workflow generates the text with an AI model.
- [ ] Name the new version in the README, the installation page,
      `compatibility/packages/README.md` and `website/src/lib/release.ts`.
      `python3 scripts/check_docs_version.py` lists what is missing.
- [ ] Add upgrade notes to `website/content/docs/guides/upgrading.mdx`.
- [ ] Measure `conformance/status.json` again with the static files. The version
      is part of the results. See [conformance/README.md](../conformance/README.md).
      `kipferl check` prints sentences from this file. If one of them changes, CI
      fails until the new results are committed, and it doesn't upload its CLI.
      Then build the CLI with `mise run build-like-release -p kipferl-cli`. If the
      documentation shows the sentence, as `commands/check.mdx` does, change it
      there too.
- [ ] Copy the files of the four `rust-assets-*` artifacts of CI into
      `crates/kipferl-cli/assets/`. Otherwise the compatibility gate fails and the
      Nix package keeps the old runtime.
- [ ] Run `mise run test` and `mise run lint-audit` on the final commit. Both
      `check` and `test` rewrite files of your own platform in
      `crates/kipferl-cli/assets/`, and `compat` changes the date in
      `tests/compat_report_pocketpy.md`. Restore them before you commit.
- [ ] Wait for CI. It must be green for all four targets and for
      "PocketPy FFI sanitizers", which looks for memory errors on Linux. A run on
      one laptop can't replace either of them.

Never copy the evidence for a package from one build to another. It belongs to
the exact runtime file that was tested.

## 2. Make a trial run before the tag

Merge the pull request. Then build the merged commit without publishing it:

```sh
gh workflow run release.yml --ref main
```

The trial run is needed, because it does more than CI: it runs the compatibility
gate on the static files that users download. It takes about 15 to 40 minutes.

- [ ] Every job of the trial run passed.
- [ ] Download `cli-linux-x86_64` or the file for your computer. Run the
      quick start of the README with it, outside the repository.

If the gate fails only here, use the files of the trial run in an Ubuntu 24.04
container to repeat the failure. The version of the system's C library can change
the last digit of a result.

## 3. Publish

```sh
git switch main && git pull --ff-only
git tag -a v<VERSION> -m "Release v<VERSION>"
git push origin v<VERSION>
```

`mise run release` asks for the version and does the same. It also commits and
pushes to `main` if the version files are not prepared.

A tag such as `v1.0.0-rc.1` publishes a prerelease. The "latest" release and the
Homebrew formula stay as they are. To turn a release candidate into a stable
version, remove the suffix everywhere and build again. Don't reuse its files.

The workflow stops before it publishes if one of these fails:

- the versions, the version in the documentation, or the product name
- the comparison of PocketPy and our patches with the original source
- the build of the full and the small runtime and the loader for each target
- static linking on Linux, the signature on macOS, and the size limits
- the start of a built app, also of macOS apps that were built on Linux
- the startup comparison with 0.9.7
- the package test: install, restore offline, and run the app after its project
  is deleted
- the documented recipes, the older module tests, and the compatibility gate for
  `linux-x86_64`

If a job fails, read its log first. Before the job "Create Release", nothing is
published. If the reason is outside the project, such as a short network problem,
repeat only that job and the ones after it, with the same tag:

```sh
gh run rerun <RUN> --failed
```

If "Create Release" itself fails, look at the release page before you repeat it,
because some files may be public already. If only "Update Homebrew Formula" fails,
the release is complete. The next section says what to do.

## 4. After publication

- [ ] Download the four CLIs with their `.sha256` files and verify them. Run
      `--version`, build a small app and an app with `--full-runtime` on the
      systems that you have.
- [ ] Homebrew: the workflow opens a pull request in `niklas-heer/homebrew-tap`.
      It never merges it. Compare the checksums, merge it, and run
      `brew update && brew upgrade kipferl`. If the job fails, run
      `mise run homebrew <VERSION>` and open the pull request by hand.
- [ ] Arch Linux: an hourly workflow in `niklas-heer/arch-repo` opens a pull
      request, but only if no older `update/packages-*` pull request is open.
- [ ] Website: merging doesn't deploy it. Deploy from `website/` on `main` with the
      commands in [website/README.md](../website/README.md), then run
      `node tests/walkthrough.mjs --live`.
- [ ] Record the homepage video again if the output that it shows has changed.
      [website/README.md](../website/README.md) explains how.
- [ ] Close the issues that the release fixes.

## Access that the workflow needs

| Name | Kind | Used for |
| --- | --- | --- |
| `HOMEBREW_APP_CLIENT_ID` | Repository variable | The GitHub App that writes to the tap |
| `HOMEBREW_APP_PRIVATE_KEY` | Secret of the `homebrew-tap` environment, only for `v*` tags | A token that works for the tap alone and expires soon |
| `OPENROUTER_API_KEY` | Repository secret | Release notes, only if no file was written |

## How the workflow keeps the files together

`build-components` builds the full runtime, the small runtime and the loader for
each target. It writes the package catalog of each runtime and compiles the
source of 1,000 popular packages with it.
`scripts/prepare_release_assets.py` then checks that the set is complete: the
components, a catalog and an audit for every target, with checksums and matching
runtime hashes. Only then does `build-cli` put them into the CLI. A missing file
stops the build. It never falls back to the files in the repository.

The release also contains `popularity-audit-<target>.json` with its CSV,
`popularity-catalog-<target>.json`, `package-catalog-<target>.json`,
`package-smoke-<target>.json`, the reports of the older module tests, and
`pocketpy-patch-verification.json`. The audit only compiles packages, so it never
marks one as tested.
