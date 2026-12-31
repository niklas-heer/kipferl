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

   `kipferl check` shows the reason to people who use the names it is about. If the case stops at something else, such as a missing
   `oct()` in a case about `Path.stat`, add `--about builtins.oct`. The lint asks for it when the case claims several names or when the
   failure speaks of a name that the case does not claim.

When a listed case passes, the runner asks you to promote it: `python3 conformance/run.py subprocess/run_text --promote`.

## Commands

| Command | What it does |
| --- | --- |
| `python3 conformance/run.py [filter ...]` | Run cases whose name or behaviour contains a filter |
| `... --runtime PATH` | Test this `pocketpy-kipferl`. The default is the newest build in `target/` |
| `... --mode raw,run,built` | Start the runtime directly, through `kipferl run`, or as a built app. `all` means all three |
| `... --kipferl PATH` | The CLI for the modes `run` and `built` |
| `... --jobs N` | Parallel cases, 4 by default |
| `python3 conformance/run.py status` | Measure everything and write `status.json` and `STATUS.md` |
| `python3 conformance/run.py ratchet --base origin/main` | Refuse to lose what an earlier commit had |
| `python3 conformance/run.py claims` | Refuse hand-written compatibility claims in public text |
| `python3 conformance/run.py fuzz [domain ...]` | Compare random small expressions |
| `python3 conformance/run.py undefined` | Look for names in Kipferl's own Python source that exist nowhere, in about 5 seconds. The build has to come from the same source |
| `python3 conformance/run.py calls [name ...] --seed N` | Call library functions with random small values, in about 20 seconds. See [Random calls](#random-calls) |
| `python3 conformance/run.py matrix [construct ...]` | Compare operators, built-in functions and methods for every combination of values |
| `python3 conformance/run.py forms [name ...]` | List the forms of a call that no case checks, for a module, a class or a function |
| `python3 conformance/run.py identity [name ...] --runtime PATH` | Compare the names, bases and identity of public classes and functions. It fails for an exception class without a reason |
| `python3 conformance/run.py differences` | Check that every name that is `different` or `unknown` has a written cause. Needs no build |
| `python3 conformance/run.py hooks [name ...] --runtime PATH` | Check that a build calls the special methods of a class, such as `__setattr__`. Takes about a second |
| `python3 conformance/run.py forms --refused [name ...] --runtime PATH` | List the forms that a build refuses and CPython accepts, in about 5 seconds |
| `python3 conformance/run.py control` | Test the harness: CPython plays the runtime, so every difference is a false alarm |
| `mise run conformance-gate` | Build everything and run all checks of a pull request |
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
| `known-failure`, `known-signature` | | Written by `--record-known`. `known-failure[core]` limits it to a tag: a mode, a profile, `linux`, `macos` or `musl` (the static Linux release files). The reason has to be a sentence |
| `known-about` | `builtins.oct, syntax.ClassDef` | The names that the reason is about. The default is the one name that the case claims |
| `known-when` | `a __hash__ of your own returns -1` | What has to happen before a program meets the difference. `kipferl check` prints it after "This matters only when". Its short output only counts the difference, unless the source shows that the program meets it. Without this line, `kipferl check` shows the difference for every use of the name, so write it for a rare one |
| `known-words` | `autocommit` | Keywords or attributes that hint at the difference. A program with one of them gets it in the short output too. Needs `known-when` |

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

`volatile` accepts three names:

- `cwd`: replaces the path of the sandbox, which is new for every run. Everything behind the path counts.
- `address`: replaces the address in a text such as `<object at 0x7f12ab34cd56>`. Another hexadecimal number counts.
- `traceback`: replaces the frames in a traceback on standard error, because frames in the standard library can never be the same. The number
  and order of the exceptions, each class and each whole message still count. Prefer `cwd`, which compares the frames too. The cases
  `builtins/traceback_*` do that for the frames of a program.

There is no free pattern, because one could hide any difference. Print a fixed or sorted value instead.

### What the comparison leaves out

Everything that the harness replaces or skips can hide a difference. This is the whole list. The reason for each stands next to its code, and
`tests/test_normalisation.py` shows what still counts.

| Where | What does not count | Why |
| --- | --- | --- |
| Cases | What `volatile` names | It differs between two runs of CPython, or can never be the same |
| Cases | The time of a file. A file that is written again with the same content | The clock decides |
| Cases | The order of steps in a case with threads. The output still counts | The system decides |
| Known failures | In `run`, the full path of the script. In `built`, how `kipferl build` words its refusal | The failure is recorded for `raw` |
| Corpus | All but the last line of standard error in 8 runs, all of it in 3 runs | Tracebacks and warnings with paths |
| Corpus | Compressed bytes, times, modes and order of archive members | The file system and the clock decide |
| Fuzzer | Expressions that take CPython more than 6 seconds | There is no answer to compare with |
| Matrix | The text of an error. `status.json` counts the texts that differ, and `matrix --texts` lists them | They would bury the wrong results |
| Matrix | The order of a set, the items of an iterator after 50, lists more than 4 levels deep | No promised order, or no end |
| Matrix | The type name of a function as a result | `repr(x)` and `type(x).__name__` compare it |
| Matrix | `is` between two equal values, `set.pop()`, powers without an end | More than one answer is right, or there is none |
| Inventory | A class where CPython has a function | A script calls both the same way |

A case that matches runs four more times, because an order that depends on memory addresses matches by luck now and then. Then a marked
copy runs. It shows whether Kipferl takes the same branches and whether the claimed symbol gives the same kind of value, such as an
object and not a dict.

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
8. **Keep helper modules simple.** A `.py` file that the case brings along may not branch, and it may not use the symbol that the case claims.
   The case may not write Python files and import them, or run code from a string.
9. **Write the claimed name as code.** The harness follows a function under another name (`fn = subprocess.run`, `partial`, a dict of
   functions, a default argument). It rejects the name as text, as in `getattr(subprocess, "run")`, because nothing can follow that.

## Status

`status.json` is the only source for compatibility claims. `STATUS.md` shows the same data to people. Write both after every change of the
runtime or of a case, with builds of the same commit:

```sh
bash conformance/build.sh
python3 conformance/run.py status --runtime target/gate/full --core-runtime target/gate/core --kipferl target/gate/kipferl
```

It runs every case four times: raw with the full and with the core runtime, through `kipferl run`, and as a built app. It refuses to write
while a case fails that is not listed. `status --check` measures again and fails if the committed files say something else, also about the
version, the target, the profiles or the modes.

What each mode proves:

- `raw` starts the runtime itself. It compares the output, the exit status and the files, the way through the program and the kind of value
  that the claimed function returns.
- `run` is `kipferl run`, with the full runtime. It compares the output, the exit status and the files.
- `built` is an app from `kipferl build`, which picks the core runtime when the program needs nothing more. It compares the same as `run`.

| Key | Content |
| --- | --- |
| `schema` | 1. New optional fields keep the number. A changed or removed field raises it |
| `python` | The CPython version that decides |
| `evidence` | One entry per tested runtime: `target`, `profile`, `mode`, `kipferl` (its version) and `sha256`. `--check` ignores only the digest, because every rebuild changes it |
| `surface_sha256` | Digest of `surface/cpython-3.12-linux.json`, the generated list of what CPython offers |
| `summary` | The counts of the sections below |
| `cases` | Per case: `sha256` of its text without the known-failure lines, `behaviours`, and `known_failures` with `reason`, `fails_as`, `about` and the measured `effect` for each tag. `wrong_before` is the first wrong output before an error. See [Causes of differences](#causes-of-differences) |
| `behaviours` | Per behaviour: `case`, `results` of the raw mode for each profile, `modes` with the results of `run` and `built` (each `pass`, `fail` or `not-applicable`), and `proof`, how the harness showed that the case tests the symbol |
| `symbols` | Per name: `status`, `kind`, and where they apply `reasons`, `rejected_keywords`, `rejected_counts` (numbers of positional arguments), `not_compared` (arguments that the probe could not decide), `limits` (errors that name a limit of Kipferl), `passing`, `failing`, `parameters_untested`, `forms` and `forms_unchecked` (see [Forms of a call](#forms-of-a-call)), and `compared`: how many results of the [matrix](#matrix) with this name are the `same` as in CPython and how many `differ` |
| `causes` | The [causes of differences](#causes-of-differences) that a program can meet, with their `names` and the reasons of each. `kipferl check` shows these sentences and never the reasons |
| `fuzz` | Per symbol: `tried`, `different` and the smallest `example` |
| `corpus` | Per script, started with `kipferl run`: `passes` and `sha256` |
| `only_in_kipferl` | Public names that CPython does not have |
| `identity` | Per class or function: how its names, bases or object differ. See [Identity and bases of classes](#identity-and-bases-of-classes) |
| `hooks` | Per special method: its `state`, how many `ways` lead to it, and each way that `differs`. See [Special methods](#special-methods) |
| `matrix` | Every combination of the [matrix](#matrix) that differs, by construct and by cause. See below |

The section `matrix` has these parts:

- `causes`: per cause a sentence `about` it, how `likely` a script meets it, the `cases` that record it, and an `example` with both results and its `effect`.
  `hook` names the special method that shows the same.
- `constructs`: per construct, such as `x + y`, how many combinations were `tried` and `differ`, and its `tables`. A table names a list of
  `values` for each letter. `differs` holds, per cause, products of values: `[["()", "(1,)"], ["3"]]` stands for `() + 3` and `(1,) + 3`, and
  `"*"` stands for every value of the list.
- `values`: the lists of values by name.
- `error_texts`: how many combinations raise the same type of exception in both, and how many of these texts `differ`, with an `example`.
  They do not count as differences.
- `cannot_make`: values that Kipferl cannot make. Every combination with one of them differs, and `differs` does not repeat them.

A symbol has one of five states:

- `verified`: it exists, takes the same arguments, passes at least one behaviour and has no known difference. This proves those behaviours only.
- `untested`: it exists and takes the same arguments. No case checks what it does. With `compared`, the matrix compared its results.
- `different`: a case, the comparison of the arguments or the fuzzer found a difference. A case that fails because of another name does not
  count here. It counts against the names in `about`.
- `unknown`: the inventory could not decide, for example because it has no instance to look at.
- `missing`: it is not there. For an attribute, that means neither on the class nor on an instance.

If an error of a single argument names a limit of Kipferl, such as "Kipferl's subprocess does not support user=", the form counts as refused. If
every form of the call ends with such an error, the value of the harness is at fault: "Kipferl can shuffle only a list". Such a text stands in
`limits`. The name keeps its state, but the limit needs a [cause](#causes-of-differences).

The inventory compares arguments by calling, because Kipferl has no `inspect`. It does not compare default values. `not_compared` lists the
keywords that got no clear answer. CPython has no signature for some functions, such as `min` and `itertools.product`. Their keywords are in
`KEYWORDS` in `harness/surface_config.py`, and a test looks in CPython's documentation for forgotten ones. Every module that Kipferl ships has to be in
`DETAILED` in `harness/surface_config.py`, or in `NOT_COMPARED` with a reason, such as a module that CPython does not have. Otherwise `status`
and a unit test fail. They read the shipped modules from `generated_modules.rs`, which a test of the runtime compares with the runtime itself.

### Forms of a call

A form is a number of arguments, such as `dir()` and `dir(value)`, or a keyword, such as `sorted(values, key=...)`. The inventory asks CPython
for the forms of every callable and tries each one in Kipferl. It passes a meaningless object, so it finds a form that Kipferl refuses, and
says nothing about the result.

```sh
python3 conformance/run.py forms --refused --runtime path/to/pocketpy-kipferl                 # everything
python3 conformance/run.py forms --refused bisect os.path super --runtime path/to/pocketpy-kipferl
```

The command names every form that Kipferl refuses without a reason, and exits with 1 if there is one. So after a fix it exits with 0. It is
part of the gate. A form that Kipferl refuses on purpose needs a line with a reason in `REFUSED` in `harness/surface_config.py`, and the line
has to go when Kipferl accepts the form. STATUS.md lists every refused form with its reason.

For the result, somebody has to call the form with real values:

- **Built-in functions, classes and methods:** the matrix has a call for every form. `status` fails if one is missing. The calls that cannot
  be generated, such as `dir()` and `print(file=...)`, are in `FORMS` in `harness/matrix_values.py`.
  `status` also fails if CPython gives every answer without a keyword too, because Kipferl could ignore that keyword. The few that never
  change an answer are in `NO_EFFECT`.
- **Modules:** a form is tested if a case that claims the name calls it that way under CPython and the call fits. The field `forms` of a
  symbol has these forms. A keyword counts only if the output of the case changes without it, because a runtime could take it and ignore
  it. The harness runs the case again under CPython and leaves the keyword out. If nothing changes, the keyword is in `forms_unchecked`:
  give it another value than the default, and print what it does. `run.py lint name-of-the-case` names such keywords. Everything else is
  in the list that `run.py forms` prints, and STATUS.md has the number for each module. The ratchet refuses to lose a tested form, to
  forget a form and to refuse a form that was accepted. So the list grows only by names that are new.

A form says nothing about combinations: `f(a, key=k)` and `f(a, b, key=k)` both count as `key=`. A function that takes any number of arguments
is called with up to three.

### Identity and bases of classes

If `binascii.Error` is the same object as `ValueError`, then `except binascii.Error` catches too much, and no result shows it. So one program
asks both runtimes for each public class and function: its names, the names in its `__mro__`, and which public names are one object.

An exception class with another base or identity than in CPython fails the gate, unless `EXCEPTIONS` in `harness/surface_config.py` gives a
reason. The line has to go when the class is right. STATUS.md lists the other differences, and `status.json` has them in `identity`.

### Special methods

If a class defines `__setattr__` and nothing calls it, its checks do not run and no error says so. The inventory cannot see that, because it lists
what the public classes of CPython have. So `harness/hook_checks.py` has a small program for each special method and each way to reach it, and
both runtimes run them all. The list comes from the data model of the pinned CPython, which has the text of its reference inside, and from the
library documentation. If the data model names a method that no program tries, the gate fails.

A hook is `called` as in CPython, `refused` with an error, or `different`. The last two need an entry in `KNOWN` in `harness/hook_checks.py` with
the state, the reason and the cases that show it. The entry has to go when the hook is right.

### Random calls

The inventory says which arguments a function takes, and nothing about its answer. `run.py calls` calls every function, class and method that is
safe to call with random small values, in both runtimes. The same seed makes the same calls. It fails for:

- **A crash.** The program ends in Kipferl and not in CPython.
- **An unstable answer.** The same call gives something else when other values lie in memory. Then the function reads what nobody passed.
- **Another result without an error,** unless `KNOWN_CALLS` in `harness/surface_config.py` has a reason.

The first two are bugs of the engine and get no reason. An error that only one runtime raises is counted. `-v` lists those of Kipferl. The nightly
job runs this with a new seed. It is no part of the gate, because a new seed can always find something new.

Some modules change the computer, wait, or answer differently each time: `NOT_RANDOM` in `harness/surface_config.py` has them. Of `os`, `shutil`,
`signal`, `subprocess`, `sys`, `time`, `inspect`, `http` and `random` only the functions in `SAFE_CALLS` take part. `asyncio`, `atexit`,
`concurrent.futures`, `copyreg`, `dis`, `faulthandler`, `gc`, `getpass`, `glob`, `grp`, `http.client`, `importlib`, `platform`, `pwd`, `queue`, `secrets`,
`tempfile`, `threading`, `unittest` and `urllib.request` do not. Cases have to cover those.

### Causes of differences

A dangerous difference can hide among hundreds of harmless ones. So every name that is `different` or `unknown` needs a cause that a person has
written down. [differences.toml](differences.toml) groups the names by cause and holds the exact text of each reason. A name that is new there,
or whose reason text changes, fails the gate. So does a line that is no longer true. A name that is different only because of a known failure
needs no line, because the case gives the reason. An unknown name with a passing case needs none either.

A cause has `about`, an `effect` and an `example`. `when` and `words` mean the same as `known-when` and `known-words` in the
[header](#header) of a case. `kipferl check` shows `about` and `when` to people, so write plain sentences.

| Effect | Meaning |
| --- | --- |
| `result` | A program goes on with another result and no error says so |
| `error` | The program stops with an error, and everything it wrote before is right |
| `unknown` | Nobody could compare the names, and `about` says why. This one needs no example |
| `message` | Only the text of a warning or an error differs |
| `accepts-more` | Only calls that CPython refuses |

`example` holds a line of Python, its result in CPython and its result in Kipferl. `run.py examples` runs it in both programs. It fails if the
example no longer differs, if it shows another effect than the file says, or if a result is another one now. Write no more into `about` than
the example shows, because nothing checks the rest of the sentence. The text of a reason also says how bad the difference is at least:
"is an alias of" can never stand under `accepts-more`. `cases` names known failures that show the same difference, so that the list has it once.
`common = true` puts the difference at the start of the list, because an ordinary script can meet it.

A function that takes too few arguments is never harmless, because it reads something that nobody passed. If such a call gives a value, the gate
fails and no cause can excuse it. If it raises another error than the one about the number of arguments, the cause has to say why.

Nobody writes the effect of a known failure. The harness measures it: if a program prints something wrong and then stops with an error, it is a
`result` and not an `error`. A cause of the matrix is a `result` as soon as one of its combinations is.

STATUS.md shows everything that gives another result first, in a part of its own, and then what raises an error.

To record a new cause, write its `[name]`, `about`, `effect` and `example` into the file, then let the command add the names:

```sh
python3 conformance/run.py differences                                     # what has no cause, and which lines are old
python3 conformance/run.py differences --cause plain-signal-numbers signal.SIGINT
python3 conformance/run.py differences --prune                             # remove the old lines
```

The command reads `status.json`, so run `status` first. It also updates STATUS.md.

## What a pull request must pass

`run.py gate` runs these checks and goes on after a failure:

1. **Status.** The committed files match a fresh run of every case in every mode, the inventory, the fuzzer with seed 0 and the corpus.
2. **Ratchet.** Compared with the target branch and the last release that has a status file, nothing gets worse: no behaviour in any mode or
   profile, no verified symbol, no corpus script, no larger share of fuzz differences, no smaller inventory, no
   [form of a call](#forms-of-a-call). The old text of an edited or
   deleted case runs again wherever it ran before. It has to pass where it passed, and take the same way through the program. Where it is a
   known failure, it has to fail as before or get a new reason. A combination of the matrix that matched has to match for ever. If the
   generator of the matrix changed, the old generator runs again on the new runtime. So nobody can weaken a case until it passes. The corpus and the harness may
   not change together with the runtime. The same goes for `known-when` and `known-words` of a known failure that is there already, because
   `kipferl check` warns less about a difference with a condition. What counts is the condition that holds in each mode, profile and system,
   so other tags or another file change nothing. A new known failure may bring its condition along.
3. **Refused forms.** Kipferl refuses no [form of a call](#forms-of-a-call) without a reason in `REFUSED`.
4. **Exception classes.** Each one has the bases and the identity of CPython, or a reason in `EXCEPTIONS`.
5. **Special methods.** Each one is [called](#special-methods), or has a reason in `KNOWN`.
6. **Undefined names.** The Python source inside Kipferl uses no global name, no import and no attribute of a module that is missing in the
   build. This covers the files in `modules/python/`, the Python text in the Rust files and in `pocketpy.c`. A function with such a name works
   until somebody calls it. An exception needs a reason in `ALLOWED` in `harness/undefined.py`.
7. **Causes.** Every name that is `different` or `unknown` has a [cause](#causes-of-differences).
8. **Examples.** Every example of a cause, here and in the [matrix](#matrix), still differs in the way that the file says.
9. **Claims.** Everything that people read about compatibility comes from the data or was checked by a person. See [Claims](#claims).

Before these, `run.py tests` runs the unit tests of the harness. They try every known way to cheat.

The release workflow runs the same gate on the files that it is about to publish, which are static musl builds. Nothing is published if it
fails. It does so for linux-x86_64 only.

Those files are static and use the C library musl, while pull requests test glibc builds. The status is about the published files, and both
gates have to produce the same one. A difference that only the published files have is a `known-failure[musl]`. A glibc build passes such a
case, and the status still says `fail`. If the published files pass it one day, the release gate asks to remove the line.

A glibc run cannot see what such a failure does, so it keeps the `effect` in `status.json` that a run with the static files measured. The
program and the signature of the failure have to be the same as there. A missing effect fails in every run. A wrong one fails in the release
gate, which measures it again. So write the status with static files when you add such a failure or edit its case.

Take the static files from the CI job that builds them for a release (`musl-gcc` on Ubuntu 24.04). `mise run build-like-release` makes the same kind of file on your machine. A static file from another toolchain, such
as Zig, rounds the last digit of `exp` and `gamma` differently, and its status is not that of the published files.

The only way to give something up is an entry in [retired.toml](retired.toml) with a public reason. A corpus script also needs
`run.py ratchet --lock-corpus`. If the script only changes, add its new `sha256` from `corpus.lock.json` to the entry. The entry then
accepts that version alone, and the script must still pass.

The nightly job fuzzes with a new seed and many more expressions, writes each new difference as a case file, runs every case in every mode
on the full and the core runtime, and runs `control`.

### Claims

Numbers belong between `<!-- conformance:summary -->` and `<!-- /conformance -->` (in MDX: `{/* conformance:summary */}` and
`{/* /conformance */}`). The block `conformance:differences` has the list of what gives another result and what raises an error.
`run.py claims --write` fills both in.

Two checks read the other text:

- Patterns look for hand-written numbers and for "fully compatible" and its relatives, in the website, the CLI, the source code, the examples
  and every Markdown file outside `conformance/` and `pocketpy/`.
- In the text that people read about Kipferl, each sentence about compatibility has to stand in
  [reviewed-claims.toml](reviewed-claims.toml). That text is the README, the website, the package descriptions, the messages and the help of
  the CLI, the script for the release notes, the newest release notes, and the newest part of the changelog. Posts about old versions are left
  out. `harness/public_text.py` decides what a sentence about compatibility is: it names CPython, Python 3, compatibility, a difference or a
  number of tests, or it says that Kipferl supports a module.

A new or changed sentence fails, and the error prints the line to add. Check first whether the sentence is true, then add it with a reason:

```toml
[[reviewed]]
file = "README.md"
reason = "It says what Kipferl does not do or does not promise"
sentences = [
    "Kipferl does not run every Python program.",
]
```

A sentence that offers a module which `status.json` lists as missing fails even with a review. A line that no text needs any more fails too.

The harness and the runtime never change in the same pull request, and `reviewed-claims.toml` belongs to the harness. So a new message of the CLI
cannot arrive together with its line. Send the line first, in an entry with `until = "0.11.0"`, the version that will have the text. Before that
version, the lines of such an entry may be needless. From then on they count like all others, so clean them up in the pull request that raises the
version: keep the lines that the text needs without `until`, and remove the rest. That may arrive with the runtime, because it only takes sentences
away. A new sentence, another reason or a later `until` may not.

The release workflow checks its generated notes with `run.py claims --file`.

Text that quotes an old number for a good reason, such as a dated blog post, goes into `allowed-claims.toml`:

```toml
[[allowed]]
file = "website/src/app/blog/example/page.tsx"
text = "the exact text, at least 20 characters"
reason = "Dated release post, and the text says that the number was wrong"
```

An old record with many such numbers gets a correction near its top and a `[[corrected]]` entry with `file` and `correction`. The check then
skips the text after the correction, and fails if the correction disappears.

## Fuzzer

The domains are `format`, `str`, `number`, `re`, `json` and `path`. A seed always gives the same expressions. Each difference shrinks to a
small expression first. `--write-cases DIR` writes cases to start from, and `--new` reports only symbols that `status.json` does not list as
different yet.

## Matrix

The matrix combines every operator, built-in function, method and special method with values of all built-in types, and compares each
combination with CPython: the result, its type and the type of the exception. The text of an error does not decide. Nobody writes these
combinations by hand. The values and constructs are in `harness/matrix_values.py`, the calls come from the inventory of CPython.

Use it before and after a fix, to find the neighbours of the gap:

```bash
python3 conformance/run.py matrix                          # everything, about 15 seconds
python3 conformance/run.py matrix 'x + y' 'x += y'         # operators
python3 conformance/run.py matrix 'enumerate('             # a built-in function
python3 conformance/run.py matrix '.split('                # a method, for every type that has it
python3 conformance/run.py matrix 'x + y' --show 50         # more examples per cause
python3 conformance/run.py matrix 'x | y' --value 'range(' # one value with every partner
python3 conformance/run.py matrix --cause dict-views       # one cause, wherever it appears
python3 conformance/run.py matrix --cause new              # differences that no known cause explains
python3 conformance/run.py matrix --texts                  # right exception, other text: the most frequent wordings
```

It tests the newest `pocketpy-kipferl` in `target/`. Pass another one with `--runtime`. The exit status is 1 if something differs.

A filter is part of a construct as the output shows it. The letters `x`, `y`, `z` and `w` stand for the values. Look at the output without
a filter to find the names.

Thousands of differences often have one cause, such as a missing type. `harness/matrix_causes.py` has a rule for each known cause, with a
sentence for people and the cases that record it. The sentence needs examples in `EXAMPLES` in `harness/matrix_values.py`. When one of them
works, correct the sentence and move the example to `FIXED`, so that the matrix still tries it. A difference that no rule knows appears as `new`. The number of combinations says how many
places a cause reaches. It does not say how important it is.

The matrix also runs small programs for the syntax. They cover every node and every optional field of CPython's grammar, every kind of
expression in every place of an expression and in every scope, every statement in every block and every pattern in every place. The list of
nodes and fields comes from CPython's `ast` module, and `status` fails if a program for one of them is missing. Use
`matrix 'place: decorator'`, `matrix 'block: finally'`, `matrix 'pattern: in list'` or `matrix program` to run a part.

A combination counts as not comparable if Kipferl cannot make one of the values, for example an `int` beyond 64 bits. Nothing is known about
such a combination until the value exists.

## Another engine

Only the modes `run` and `built` know the Kipferl CLI. Everything else accepts any program that runs `PROGRAM script.py arguments`. Pass it
with `--runtime`. `control` proves this with CPython itself.

## The older tests

`tests/cpython` holds adapted tests that once reported 1,725 passes out of 1,725 while `subprocess.run(text=True)` failed. They accept
several results and never say which behaviour they cover, so they cannot support a claim. They still catch crashes and regressions within a
few seconds. That is why `tests/compat_runner.py` stays as a check, prints no share of passing tests and points here.

## Known limits

- A person has to judge whether the words of a behaviour say more than its case shows. `os.path.join.handles-every-edge-case` with one
  simple call passes every automatic check.
- The gate runs the harness of the pull request itself. The ratchet forces a harness change into a pull request of its own, and a reviewer
  has to read it.
- Nobody but a person checks that a sentence in `reviewed-claims.toml` is true, and whether `about` says more than its example shows.
- A claim without any of the words in `harness/public_text.py`, such as "it runs what you have", is not found. Pictures and the text on
  GitHub, Homebrew and other sites are not read.
- The example of a cause covers one of its names. The others have only the text of their reason.
- The harness follows a claimed function under another name, but not a claimed class: `P = subprocess.Popen; P(...)` does not report what
  kind of object it gives. The output and the path through the file still count.
- A function that the standard library calls in another thread on behalf of the case is not counted as a use of the claimed name.
- Only linux-x86_64 is measured. macOS and ARM have no status yet. Their release jobs prove that the programs start, build a small app,
  install packages and run the documented recipes, and nothing about CPython.
- For some `runtime.*` behaviours, and for operators of built-in types, the proof that the case tests the claim is weak. The field `proof`
  says `reviewed` or `operator` there.
- The marked copy runs in the raw mode only.
- Known failures without a tag accept any ordinary failure in the modes `run` and `built`.
- The local cache of CPython's results is trusted. CI starts without one.
