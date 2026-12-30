# Conformance: what Kipferl can prove about Python

A case is an ordinary Python file. The runner executes the same file under CPython 3.12.14 and under Kipferl, each in a fresh
directory, and compares everything the program did. CPython's result is the expected result. Nobody writes it by hand.

The unit of a claim is a named **behaviour**, such as `subprocess.run.text-decodes-output`. We say "passes these behaviours on this
target". We never say that a function, a module or Kipferl as a whole is fully compatible.

## Add a case

1. Create `conformance/cases/<area>/<name>.py`:

   ```python
   # behaviour: subprocess.run.text-decodes-output
   import subprocess

   result = subprocess.run(["printf", "a\\nb\\n"], capture_output=True, text=True)
   print(type(result).__name__, result.returncode)
   print(repr(result.stdout), repr(result.stderr))
   ```

2. Build the runtime and run your case:

   ```sh
   cargo build --locked -p kipferl-runtime
   python3 conformance/run.py subprocess/run_text
   ```

3. Read the diff. `-` is CPython and `+` is Kipferl. Fix Kipferl until the case passes.

4. If the fix has to wait, list the failure. The runner writes the lines for you:

   ```sh
   python3 conformance/run.py subprocess/run_text --record-known "run() returns a dict and has no text="
   ```

When a listed case passes, the runner asks you to promote it: `python3 conformance/run.py subprocess/run_text --promote`.

## Commands

| Command | What it does |
| --- | --- |
| `python3 conformance/run.py [filter ...]` | Run cases whose name or behaviour contains a filter |
| `... --runtime PATH` | Test this `pocketpy-kipferl`. The default is the newest build in `target/` |
| `... --mode raw,run,built` | Start the runtime directly, through `kipferl run`, or as a built app. `all` means all three |
| `... --kipferl PATH` | The CLI for the modes `run` and `built` |
| `... --jobs N` | Parallel cases, 4 by default |
| `python3 conformance/run.py lint [filter ...]` | Check the cases themselves, without Kipferl |
| `... -v` | Also show passing cases and how known failures fail |

The exit status is 0 only if every case passes or fails exactly as listed. CPython's results are cached in `target/conformance`.
Kipferl's results are never cached.

## Script corpus

[corpus/](corpus/README.md) holds 50 whole command-line scripts. Their score is separate from the cases, and it counts scripts, not runs.
A script counts only if every one of its runs matches CPython.

```sh
python3 conformance/run.py corpus --runtime path/to/pocketpy-kipferl    # all 50, about 10 seconds
python3 conformance/run.py corpus tree_view log_summary                 # some scripts, with the newest build in target/
python3 conformance/run.py corpus --mode run --kipferl path/to/kipferl  # through the CLI
```

The command ends with the first errors that stop the most scripts.

## Header

The header is the block of comment lines at the top of the file. Lines that are not `key: value` are ordinary comments.

| Key | Example | Meaning |
| --- | --- | --- |
| `behaviour` | `json.loads.rejects-trailing-comma` | Required, may repeat. The symbol, a dot, then two or more words joined by hyphens |
| `argv` | `--name "Ada L"` | Arguments, split like a shell command |
| `stdin` | `"one\ntwo\n"` | A Python string literal. The default is empty input |
| `file` | `data/in.txt "hello\n"` | A file in the working directory, may repeat. The content is a string or bytes literal |
| `env` | `NAME=value` | An extra environment variable, may repeat |
| `volatile` | `traceback` | A field that may differ, may repeat. See below |
| `timeout` | `20` | Seconds, 10 by default and 30 at most |
| `targets` | `linux` | Where the case applies. The default is `linux, macos` |
| `profiles` | `full` | `core`, `full` or both. Use `full` for modules that the core runtime leaves out |
| `modes` | `raw` | `raw`, `run`, `built`. The default is all |
| `known-failure`, `known-signature` | | Written by `--record-known`. `known-failure[core]` limits it to a tag |

How to name the symbol:

- a function, class or constant of a module: `subprocess.run`, `os.sep`
- a method or attribute: `pathlib.Path.read_text`, `subprocess.CompletedProcess.stdout`
- a builtin: `builtins.open`, `builtins.str.upper`
- syntax: `syntax.` and the name of the `ast` node, such as `syntax.Nonlocal` or `syntax.MatchMapping`
- the program as a whole: `runtime.traceback`, `runtime.exit-status`, `runtime.argv`, `runtime.stdin`, `runtime.stdout`, `runtime.stderr`,
  `runtime.signals`, `runtime.imports`

One case owns a behaviour. Split a case when it covers unrelated things.

## What is compared

Standard output and standard error byte for byte, the exit status or signal, and every file created, changed or removed, with its
content and permissions. Both programs get the same input, an empty home directory, `TZ=UTC`, a UTF-8 locale and a `PATH` with only
`sh cat echo env false head ls printf pwd sleep sort tail touch tr true wc`.

`volatile` accepts four names:

- `traceback`: ignores the stack frames of an uncaught exception. Its class and message still count.
- `cwd`: replaces the path of the sandbox.
- `tmp-names`: replaces random names from `tempfile`.
- `address`: replaces object addresses.

There is no free pattern, because one could hide any difference. Print a fixed or sorted value instead.

## Rules for cases

The lint enforces these. They exist because the old suite accepted a dict or an object, so it passed while `subprocess.run` was wrong.

1. **Print the value itself**, with `repr` for text. Do not print `"ok"`, and do not use `assert`. CPython decides what is right.
2. **Do not look at the runtime.** No `sys.version`, `sys.implementation`, `platform`, `hasattr`, `getattr` with a default, `exec` or
   `importlib`, unless that is the behaviour you test.
3. **Do not accept alternatives.** No `isinstance(x, (A, B))`, no `x in (0, 1)`. Every branch, every `or` operand, every function and every
   `except` block in the file must run under CPython. The path through the file must be the same in Kipferl.
4. **Show what you caught.** Write `except ValueError as error: print(type(error).__name__, error.args)`. To show that nothing was raised,
   put the `print` inside the `try` block.
5. **Use the symbol you claim.** The harness replaces it with a function that does nothing. If your output stays the same, the case
   does not test it.
6. **Be repeatable.** Two CPython runs with different hash seeds must agree. Sort sets, and do not print times or process IDs.
7. **Test the edges:** empty input, errors, repeated calls, and two modules together.
