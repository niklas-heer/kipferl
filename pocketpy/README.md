# PocketPy Vendor

This directory contains the patched PocketPy C runtime embedded by Kipferl's
Rust host.

## Contents

- `vendor/pocketpy.c` and `vendor/pocketpy.h`: the vendored interpreter source.
- `POCKETPY_VERSION`: the tracked upstream revision.
- `patches/`: Kipferl's ordered patch manifest and patch files.

Cargo compiles the interpreter through `crates/pocketpy-sys/build.rs`. The
production host, module bindings, CLI, and universal loader are Rust. Use the
shared [mise development setup](../docs/development.md); there is no separate
PocketPy build command.

## Updating PocketPy

From the repository root, check whether a newer upstream release exists:

```console
./scripts/check-pocketpy-version.sh
```

A newer release makes this check exit with status 1. Status 2 means that the
check failed: GitHub did not answer, or its answer has no version. Set `GH_TOKEN`
if GitHub refuses the request because of its rate limit.

A workflow runs the same check every Sunday. It keeps one open issue with the
label `pocketpy-update` and changes that issue when an even newer version
appears. To skip a version, close its issue. The workflow then opens the next
issue only for a newer version.

When intentionally updating the vendor sources:

```console
./scripts/check-pocketpy-version.sh --update
```

The updater downloads both files and checks them before it replaces the vendored
ones, so a failed download changes nothing. It then updates `POCKETPY_VERSION`
and applies the patches of `pocketpy.c` in order. It stops at the first patch
that does not apply. In that case, correct the patch file for the new source, then
apply it and the ones after it in order with `git apply`. Remove patches that
the release makes unnecessary, also from the manifest. Do not run
`apply-pocketpy-patches.sh` again on a partly patched file: later patches change
the same lines, so it cannot recognize the earlier ones.

Apply the patches of `pocketpy.h` separately:

```console
git apply pocketpy/patches/header/*.patch
```

Review the resulting vendor and version diff.

Verify both the local patchset and reconstruction from the recorded upstream
revision, then run the complete local checks:

```console
mise run check-pocketpy
mise run lint-audit
mise run test
```

`check-pocketpy` needs network access to verify the upstream source. `test`
includes full/core Rust suites, doctests, compatibility against the pinned
CPython, vision scenarios, recipe packaging, and the website. These checks are
complementary: the compatibility task executes the fresh raw runtime, while
packaged applications use the CLI's embedded runtime assets. Refreshing those
release assets and validating each target remains part of release preparation.
CI additionally exercises PocketPy callbacks and lifecycle under Linux address
and undefined-behavior sanitizers.

Regenerate the checked-in Rust FFI declarations when the public C API changes:

```console
mise run bindings
```

This optional maintenance task requires `bindgen-cli` and libclang. Review the
generated declaration changes and rerun the checks after regeneration; neither
tool is needed for ordinary builds using the checked-in bindings.
