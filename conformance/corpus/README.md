# Script corpus

50 command-line scripts that show how much ordinary Python runs without changes.
25 were written by people and copied from public repositories. 25 are new and
do the small jobs that developers ask coding agents for. [SOURCES.md](SOURCES.md)
lists them all.

The scripts were chosen and written without looking at what Kipferl supports.
Keep it that way: do not change a script to make it pass, and do not remove one
because it fails.

## Check the corpus

```bash
python3 conformance/corpus/validate.py             # every run twice with CPython
python3 conformance/corpus/validate.py tree_view   # one script
python3 conformance/corpus/validate.py --show tree_view
python3 conformance/corpus/validate.py --against "/usr/bin/kipferl run" --output report.json
```

The Python version comes from `mise.toml`. Each run gets a fresh directory, a
small fixed environment and its own hash seed. The check fails if two runs
differ, or if the output contains an absolute path or the host name.

CPython's output is the only reference. It is computed on each run and never
stored. A script passes when all its runs match. Some runs expect an error, so
use the number of scripts, not the number of runs, as the score.

Some runs need `git` and `sh`.

## case.toml

Each `[[run]]` has these keys. Only `name` and `argv` are required.

| Key | Meaning |
|---|---|
| `name`, `argv` | Name of the run and arguments after `script.py` |
| `stdin`, `stdin_file` | Input text, or the name of a file in `fixtures/` |
| `env` | Extra environment variables |
| `files` | Extra input files as `path = "content"` |
| `setup` | Commands to run first. `python` means the pinned CPython |
| `compare` | Any of `stdout`, `stderr`, `stderr_last_line`, `exit_code`. The default is `stdout`, `stderr` and `exit_code` |
| `outputs` | Glob patterns for files whose bytes are compared |
| `sqlite` | Databases whose content is compared |
| `archives` | Zip and tar files whose member names and content are compared |

`fixtures/` is copied into the working directory of each run. `stderr_last_line`
is for runs that end with a traceback, because the traceback contains paths.
