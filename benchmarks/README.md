# Benchmarking Kipferl

The other Markdown files in this directory preserve measurements from specific
migration stages. Their runtime contents, dependencies, artifact sizes, and size
ceilings may differ from the current project. Keep those observations dated;
record new measurements with the revision, toolchain, host, profile, and workload
rather than overwriting the historical tables.

## Loader microbenchmarks

From the repository root:

```console
mise run bench
```

The pinned Criterion benchmark measures bounded bundle inspection and validation
of an already populated loader cache. Each operation uses fixtures with 1 KiB
and 1 MiB runtime and Python payloads, giving four cases. Fixture setup happens
outside the timed operations. Failures abort measurement instead of producing
success-shaped timings. HTML results are written under `target/criterion/`.

These results separate inspection overhead from warm cache validation. They do
not measure process startup, cold cache extraction, Python execution, or foreign
platform performance. Run benchmarks without competing builds or test suites;
compare the same toolchain and host before attributing a difference to code.
Criterion is a development-only dependency of the loader benchmark.

## Start times on the homepage

`startup_cpython.py` compares CPython with a published Kipferl on Linux. Both run
the same files: hello world, a tool with argparse and json, and a long
calculation. It writes `startup_cpython.json`, and
[kipferl.dev](https://www.kipferl.dev) shows the numbers of that file:

```console
python3 benchmarks/startup_cpython.py --kipferl ./kipferl --python python3.12
```

The script waits until other programs leave the computer alone. It leaves out
every block of runs in which they did not. Without other work it needs about a
minute.

## Runtime startup and script execution

Build and measure the fresh host runtime explicitly:

```console
mise run build-runtime
mise exec -- python3 benchmarks/migration_baseline.py \
  --candidate 'Current=target/release/pocketpy-kipferl' \
  --runs 100 --warmups 10 --seed 42
```

The default workload is `-c pass`. Use `--code '...'` for another expression or
`--script path/to/workload.py` for script wall time. Repeat `--candidate LABEL=PATH`
to compare saved binaries; every candidate must support the same workload. The
runner warms each candidate, randomizes round-robin order using the supplied
seed, requires every process to succeed, and reports file size, median, and p95.
Keep copies of the compared binaries and record the source revisions that
produced them. The script's default candidate pair references the old Zig
migration artifacts, so supply `--candidate` for current work.

These are warm host-process measurements, including launch and exit overhead.
They are not cold-start measurements or a promise about other machines. The
10 ms startup objective used in earlier reports is a product goal, not a hard
timing gate in CI.

## Startup regression gate

`benchmarks/startup_gate.py` builds three programs with 0.9.7 and with the new
version and runs them in turn on the same host: `startup_hi.py` (hello world),
`startup_cli.py` (`argparse`, `json`, `subprocess`, `pathlib`) and
`startup_full.py` (`sqlite3`, which needs the full runtime). Each program has
two limits:

- The goal: at most one third of the median of 0.9.7 (`--max-ratio`).
- The recorded speed: `startup_speed.json` holds the ratio that each target
  reached. A run may be slower by `allowed_factor`, because runners differ. A
  target without an entry gets a warning.

macOS needs a few milliseconds to start any program, even an empty one, and
Kipferl cannot change that. So the check on a Mac also runs an empty C program in
every round and subtracts its median from both times. The goal applies to hello
world and `sqlite3` there. The `argparse` program misses it, so it only has to
keep its recorded speed. `without_system_start` and `goal` in
`startup_speed.json` hold these rules.

After a change that makes startup faster on purpose, copy the new ratios from
the JSON report of the CI run into `startup_speed.json`. If a change makes it
slower on purpose, change the numbers in the same pull request and say why.

```console
python3 benchmarks/startup_gate.py \
  --baseline-release v0.9.7 \
  --candidate-kipferl target/release/kipferl \
  --rounds 40 --warmups 5
```

The new programs use the runtimes inside the CLI, as they do for users. So
embed the runtimes of the same commit before you build the CLI. With
`--candidate-runtime-dir` you measure other runtimes. Such a result does not
belong in `startup_speed.json`.

Pass `--download-dir DIR` to keep the 0.9.7 download for the next run, or
`--baseline-hi`, `--baseline-cli` and `--baseline-full` to use programs that you
built before. `--json path.json` writes the samples, medians, sizes and ratios.

## Standalone applications and release sizes

The CLI embeds checked-in runtime assets; a newly built raw runtime is not
implicitly used by `kipferl build`. When comparing packaged applications, record
the embedded asset revision as well as the CLI revision. See the updated
[tree-shaking procedure](tree_shaking_baseline.md#reproduce-locally) and the
[development guide](../docs/development.md#know-which-runtime-you-tested).

The current CI release matrix enforces these uncompressed artifact limits,
strictly below the listed number of bytes:

| Artifact | Limit |
| --- | ---: |
| Full runtime | 6,000,000 |
| Core runtime | 3,050,000 |
| Loader | 1,000,000 |
| CLI with embedded runtimes | 9,250,000 |

The source of truth is
[check_release_sizes.py](../scripts/check_release_sizes.py). These limits are regression budgets, not
measurements. Cross-target release acceptance also requires native smoke tests
and static-link checks for Linux; local benchmarking alone does not establish
that a release works on all four targets.
