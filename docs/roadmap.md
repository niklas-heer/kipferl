# Direction and roadmap

Kipferl turns a command-line script written in Python into one executable. The
people who use the finished tool install nothing else. This page says what we
aim for, what comes next, and what we leave out.

For what works today, read the [README](../README.md) and
[the status page](../conformance/STATUS.md). Nothing on this page is a promise
about a release.

## What we aim for

- An ordinary command-line script runs without changes. If it can't, the author
  learns that before they ship: `kipferl check` names the known problems, and the
  rest is written down.
- The result is one small file that starts at once.
- Tables, progress bars, menus and prompts are there without extra packages.
- Every statement about Python comes from a comparison with CPython, the standard
  Python. [How the comparison works](../conformance/README.md).

## Next: CPython as the default engine

Today Kipferl runs programs on PocketPy, a small Python engine that we extend.
It is the reason for the small files and the fast start. It is also the reason
for most of the [differences from CPython](https://kipferl.dev/docs/guides/differences).

The next big version will use the real CPython by default. Today's engine stays
available with `kipferl build --tiny` for people who prefer the smaller file.
We agreed on this on 2026-12-30. The work has not started, and it will get its
own plan with measured sizes and start times.

Until then, 0.11.x releases fix bugs and improve what is there. We don't plan
large new parts of the standard library for today's engine.

## Ideas for later

We have not decided on any of these. Open an issue if one of them would help you.

- `tui`: a tree view, several progress bars at once, a list of tasks with their
  state, columns, and cell alignment in tables
- `input`: filter the choices of a menu by typing, and suggestions while you type
- Windows as a build target
- Text width for terminals that draw some emoji or old Asian characters wider or
  narrower than the Unicode standard says
- A complete example app in this repository that people use for real work

## What we leave out

- `tkinter`, `curses` and other graphical or full-screen toolkits
- Kipferl as a replacement for `pip` or for a development environment. It is made
  for command-line tools that you give to other people.

## Older decisions

- [Rust review](rust-review.md): lint rules, and which tools and crates we use or
  rejected
- [Rust optimization measurements](../benchmarks/rust_optimization_baseline.md):
  compiler settings and libraries that we compared
- [The move from Zig to Rust](history/rust-migration.md)
