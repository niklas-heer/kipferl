# Working on this project

This is a command-line program written in Python 3.12 and run by **Kipferl**.
Kipferl runs it with its own small Python runtime, not with CPython, and can turn it into one executable.

## Check every change

```sh
kipferl check --json   # what the program uses and Kipferl lacks
kipferl test           # the tests
kipferl run -- --help  # the program itself; arguments go after --
```

Do not guess what Kipferl supports, and do not rely on lists from memory. Run `kipferl check --json` after each change and fix what it reports.

- Exit status 0: nothing unsupported was found. 1: something is unsupported or not valid Python 3.12. 2: the check could not run.
- Each entry in `findings` has `file`, `line`, `column`, `name`, `reason`, and often a `suggestion`.
- `status` is one of:
  - `unsupported`: fails in Kipferl. Replace it.
  - `invalid`: not valid Python 3.12.
  - `different`: works, with the difference that `reason` describes.
  - `unknown`: cannot be decided by reading the source. Run that code to find out.
- `guarded: true` means that the program handles the gap itself, for example with `except ImportError`.
- `untested` lists names that no test compares with CPython yet. They may behave differently, so test them.

`kipferl check --schema` prints the JSON Schema. A clean check does not prove that the program works: run the tests and the program too.

## Terminal interface

These modules come with Kipferl and need no installation:

```python
import input
import tui

tui.box("Ready", title="Status", border_color="cyan")
tui.table([["Name", "Size"], ["app.py", "2 KB"]], headers=True)
tui.progress(3, 10, label="Copying")  # call tui.progress_done() at the end
tui.success("Done")                   # also error, warning and info
name = input.prompt("Name?", default="Ada")
color = input.select("Color?", ["Red", "Blue"])
if input.confirm("Continue?"):
    ...
```

All names and parameters are in `.kipferl/stubs/tui.pyi` and `.kipferl/stubs/input.pyi`. If the folder is missing, run `kipferl init --stubs`.

- Print results to standard output and errors to standard error.
- Show progress bars only when `sys.stdout.isatty()` is true, so that piped output stays clean.

## Packages

- Prefer the standard library and local modules.
- `kipferl add <requirement>` installs a pure Python package from PyPI. There is no pip and no virtual environment. Packages with compiled code, such as numpy, cannot run.
- Commit `kipferl.json` and `kipferl.lock`. `kipferl sync --locked` restores the packages.

## Tests

- Tests are files named `test_*.py` in `tests/`. Each runs in its own process, and a failed `assert` fails it.
- Keep work out of the top level of the program (`if __name__ == "__main__":`), so that a test can import it.

## Ship it

- `kipferl build` writes one executable for this computer. Use `--target` for another one, and `--full-runtime` when modules are imported by a name that is known only at run time.
- `kipferl release` writes archives, an installer and a Homebrew formula for all systems.
- Name data files in `assets` in `kipferl.json`, and find them relative to `__file__`.

Documentation: https://kipferl.dev/docs
