# __APP_NAME__

__WHAT__ Built with [Kipferl](https://kipferl.dev). The program is in `__FILE__`.

```sh
kipferl run              # start it
kipferl run -- --help    # arguments go after --
kipferl dev              # start it again after every change
kipferl test             # run the tests in tests/
kipferl check            # find Python that Kipferl does not support
```

Try:

```sh
__EXAMPLES__
```

## Ship it

```sh
kipferl build            # one executable: dist/__OUTPUT__
kipferl release          # archives, an installer and a Homebrew formula
```

The executable needs no Python on the computer that runs it. Test it outside this folder before you share it.

## What is in this folder

- `kipferl.json`: the version, the program to start, the output, data files to include (`assets`) and test folders. Paths are relative to this folder.
- `tests/`: every `test_*.py` is a Python script. A failed `assert` makes `kipferl test` fail.
- `.kipferl/` and `pyrightconfig.json`: autocomplete for your editor. Installed packages also go to `.kipferl/`, which Git ignores.

Add a pure Python package with `kipferl add <requirement>`, and commit `kipferl.json` and `kipferl.lock`. `kipferl sync --locked` restores the packages. See https://kipferl.dev/docs/guides/packages for what works today.

## Coding agents

Kipferl runs Python with its own runtime, which does not have everything that CPython has. Tell your agent to run `kipferl check --json` after each change: it lists what is unsupported, with the line and often a replacement. `kipferl init --ai all` adds instructions for common agents.
