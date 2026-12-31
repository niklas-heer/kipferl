<p align="center">
  <img src="assets/kipferl-header.png" alt="A Python script enters a mint-green bakery oven and comes out as one golden crescent pastry, a standalone program." width="100%">
</p>

<h1 align="center">Kipferl</h1>

<p align="center">
  <strong>Build one small executable from a Python script.</strong>
</p>

<p align="center">
  <a href="https://github.com/niklas-heer/kipferl/actions/workflows/ci.yml"><img src="https://github.com/niklas-heer/kipferl/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/niklas-heer/kipferl/releases"><img src="https://github.com/niklas-heer/kipferl/actions/workflows/release.yml/badge.svg" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT"></a>
</p>

You write a command-line tool in Python, and Kipferl turns it into one file. The
people who use it need no Python, no `pip` and no virtual environment.

Take a small script, `hello.py`:

<!-- docs: file hello.py -->
```python
import sys
import tui

name = sys.argv[1] if len(sys.argv) > 1 else "world"
tui.box(f"Hello, {name}!", title="Kipferl", border_color="green")
```

Build it, then run it:

<!-- docs: run -->
```bash
kipferl build hello.py -o hello
./hello Ada
```

<!-- docs: ends -->
```text
╭─ Kipferl ───╮
│ Hello, Ada! │
╰─────────────╯
```

- **One small file.** It holds your code, your data files and the runtime. A
  simple app has about 2.8 MB on Linux.
- **Starts fast.** Hello world starts in under 2 ms on our Linux test machine.
  [How we measure](benchmarks/README.md).
- **Looks good.** Boxes, tables, progress bars, menus and prompts are built in.
- **Warns you early.** `kipferl check` names known problems in your program before
  you build it. It doesn't run your code.
- **Ready to share.** `kipferl release` builds for macOS and Linux and writes the
  checksums, an install script and a Homebrew formula.

[Documentation](https://kipferl.dev/docs) ·
[See how it works on kipferl.dev](https://www.kipferl.dev) (a simulation in the browser) ·
[Changelog](CHANGELOG.md) · [Releases](https://github.com/niklas-heer/kipferl/releases)

## Does my script work?

Often, but not always. Kipferl runs Python 3.12 code on its own small runtime, not
on CPython, the standard Python. Ask before you build:

<!-- docs: run -->
```bash
kipferl check hello.py
```

The check compares your program with what our tests know. It can miss a problem, so
test the finished app too.

We run the same code in CPython and in Kipferl, and only an equal result counts:

<!-- conformance:summary -->
Compared with CPython 3.12.14 on linux-x86_64, Kipferl passes 1515 named behaviours and is known to differ in 103. 37 of 50 ordinary scripts run unchanged. See [what is proven and what is not](https://github.com/niklas-heer/kipferl/blob/main/conformance/STATUS.md).
<!-- /conformance -->

These things don't work yet:

- integers beyond 64 bits. The program stops with an `OverflowError`.
- `async` and `await`, threads and `multiprocessing`
- classes with several base classes, metaclasses, and classes that extend `int`,
  `str`, `list` or `tuple`
- packages with native code, such as numpy
- some modules, such as `decimal`, `ast` and `urllib.request`

[Differences from CPython](https://kipferl.dev/docs/guides/differences) has the
whole list, and [the status page](conformance/STATUS.md) every module.

## Quick start

Install [Kipferl v0.11.0](https://github.com/niklas-heer/kipferl/releases/tag/v0.11.0)
with Homebrew on macOS or Linux:

```bash
brew install niklas-heer/tap/kipferl
```

[Installation](https://kipferl.dev/docs/getting-started/installation) has the
direct downloads and the packages for Arch Linux and Nix. Now create a project:

<!-- docs: run -->
```bash
kipferl new greeter
cd greeter
kipferl run -- tools git python3   # everything after -- goes to your program
kipferl dev                        # run again after every change, stop with Ctrl-C
kipferl test
kipferl build
./dist/greeter --help
```

You get a small program with a test, and autocomplete for your editor.
[Your first app](https://kipferl.dev/docs/getting-started/quick-start) explains each
step. `--template api` starts with an HTTP client and `--template interactive` with
menus and questions.

## Comparison

| | Python + PyInstaller | Go or Rust | **Kipferl** |
|---|:---:|:---:|:---:|
| **You write** | Python | Go or Rust | **Python** |
| **Users need** | Nothing | Nothing | **Nothing** |
| **Boxes, menus, prompts** | Extra packages | Extra packages | **Built in** |
| **Build for another system** | On that system | Yes | **Yes** |
| **All of Python and PyPI** | Yes | No | **No, [see above](#does-my-script-work)** |

Choose PyInstaller if you need numpy, `async` or any package from PyPI. Choose
Kipferl if you want a small tool that starts at once.

## Read more

| You want to | Read |
| --- | --- |
| see complete, tested tools | [Recipes](https://kipferl.dev/docs/guides/recipes) |
| know which modules exist | [Modules](https://kipferl.dev/docs/modules) |
| use a package from PyPI | [PyPI packages](https://kipferl.dev/docs/guides/packages) |
| pack data files or build for another system | [Portable applications](https://kipferl.dev/docs/guides/packaging) |
| publish your app | [Release an app](https://kipferl.dev/docs/commands/release) |
| move a project to a new version | [Upgrade notes](https://kipferl.dev/docs/guides/upgrading) |
| know why it is small and fast, or where the name comes from | [How Kipferl works](https://kipferl.dev/docs/guides/how-it-works) |
| know what comes next | [Direction and roadmap](docs/roadmap.md) |

## Contributing

Reports of scripts that don't work help the most. Please
[open an issue](https://github.com/niklas-heer/kipferl/issues) with a small example.
Did you build something with Kipferl? Tell us, and we link it here.

To change Kipferl itself, install [mise](https://mise.jdx.dev/installing-mise.html)
and a C compiler, then follow the
[development guide](https://kipferl.dev/docs/guides/development).

## License

MIT, see [LICENSE](LICENSE).
