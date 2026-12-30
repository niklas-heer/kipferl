# Sources

## Scripts written by people

Each `script.py` is an exact copy of the file at the linked commit. The author is
the person who first committed or signed the file. Git history has the other
contributors.

| Script | What it does | Source | Commit | Author | Licence |
|---|---|---|---|---|---|
| `cpython_diff` | Compare two files as ndiff, context diff or HTML | [python/cpython: Tools/scripts/diff.py](https://github.com/python/cpython/blob/b494f5935c92951e75597bfe1c8b1f3112fec270/Tools/scripts/diff.py) | `b494f5935c92951e75597bfe1c8b1f3112fec270` | Raymond Hettinger | [PSF-2.0](licenses/python_cpython.txt) |
| `cpython_md5sum` | Print MD5 checksums | [python/cpython: Tools/scripts/md5sum.py](https://github.com/python/cpython/blob/b494f5935c92951e75597bfe1c8b1f3112fec270/Tools/scripts/md5sum.py) | `b494f5935c92951e75597bfe1c8b1f3112fec270` | Guido van Rossum | [PSF-2.0](licenses/python_cpython.txt) |
| `cpython_reindent` | Reindent Python files to four spaces | [python/cpython: Tools/scripts/reindent.py](https://github.com/python/cpython/blob/b494f5935c92951e75597bfe1c8b1f3112fec270/Tools/scripts/reindent.py) | `b494f5935c92951e75597bfe1c8b1f3112fec270` | Tim Peters | [PSF-2.0](licenses/python_cpython.txt) |
| `cpython_byext` | Count files, lines and words by extension | [python/cpython: Tools/scripts/byext.py](https://github.com/python/cpython/blob/b494f5935c92951e75597bfe1c8b1f3112fec270/Tools/scripts/byext.py) | `b494f5935c92951e75597bfe1c8b1f3112fec270` | Guido van Rossum | [PSF-2.0](licenses/python_cpython.txt) |
| `precommit_pretty_format_json` | Check or fix the format of JSON files | [pre-commit/pre-commit-hooks: pre_commit_hooks/pretty_format_json.py](https://github.com/pre-commit/pre-commit-hooks/blob/79a2c1e56f04a0c0151216e748d57d3f0c2e476d/pre_commit_hooks/pretty_format_json.py) | `79a2c1e56f04a0c0151216e748d57d3f0c2e476d` | Léo Cavaillé | [MIT](licenses/pre-commit_pre-commit-hooks.txt) |
| `precommit_requirements_fixer` | Sort requirements.txt | [pre-commit/pre-commit-hooks: pre_commit_hooks/requirements_txt_fixer.py](https://github.com/pre-commit/pre-commit-hooks/blob/79a2c1e56f04a0c0151216e748d57d3f0c2e476d/pre_commit_hooks/requirements_txt_fixer.py) | `79a2c1e56f04a0c0151216e748d57d3f0c2e476d` | Cameron Paul | [MIT](licenses/pre-commit_pre-commit-hooks.txt) |
| `precommit_debug_statements` | Find debugger calls in Python files | [pre-commit/pre-commit-hooks: pre_commit_hooks/debug_statement_hook.py](https://github.com/pre-commit/pre-commit-hooks/blob/79a2c1e56f04a0c0151216e748d57d3f0c2e476d/pre_commit_hooks/debug_statement_hook.py) | `79a2c1e56f04a0c0151216e748d57d3f0c2e476d` | Anthony Sottile | [MIT](licenses/pre-commit_pre-commit-hooks.txt) |
| `realpython_sha1sum` | Print SHA-1 checksums | [realpython/materials: python-command-line-arguments/sha1sum_argparse.py](https://github.com/realpython/materials/blob/2561b472c0d59ab4b25340b6f4c5e05f08b8b0a4/python-command-line-arguments/sha1sum_argparse.py) | `2561b472c0d59ab4b25340b6f4c5e05f08b8b0a4` | Real Python | [MIT](licenses/realpython_materials.txt) |
| `geekcomputers_batch_rename` | Change the extension of many files | [geekcomputers/Python: batch_file_rename.py](https://github.com/geekcomputers/Python/blob/a014e84530ccb2cc84953293579d8dfa72fc1685/batch_file_rename.py) | `a014e84530ccb2cc84953293579d8dfa72fc1685` | Craig Richards | [MIT](licenses/geekcomputers_Python.txt) |
| `geekcomputers_time_delta` | Seconds between two timestamps | [geekcomputers/Python: time_delta.py](https://github.com/geekcomputers/Python/blob/a014e84530ccb2cc84953293579d8dfa72fc1685/time_delta.py) | `a014e84530ccb2cc84953293579d8dfa72fc1685` | Hamid Reza Bakhtaki | [MIT](licenses/geekcomputers_Python.txt) |
| `eliben_history_histogram` | Most used commands in a shell history | [eliben/code-for-blog: 2016/persistent-history/persistent-history-histogram.py](https://github.com/eliben/code-for-blog/blob/cead817894a86353544300b425c66ea4ba2e97fe/2016/persistent-history/persistent-history-histogram.py) | `cead817894a86353544300b425c66ea4ba2e97fe` | Eli Bendersky | [Unlicense](licenses/eliben_code-for-blog.txt) |
| `norvig_lispy` | Scheme interpreter with macros | [norvig/pytudes: py/lispy.py](https://github.com/norvig/pytudes/blob/1df0cdecd67e718fe2b2b328a46f845aa88ff945/py/lispy.py) | `1df0cdecd67e718fe2b2b328a46f845aa88ff945` | Peter Norvig | [MIT](licenses/norvig_pytudes.txt) |
| `publicapis_format` | Check the format of the public-apis README | [public-apis/public-apis: scripts/validate/format.py](https://github.com/public-apis/public-apis/blob/549fabe7ae8938968e2fe3786e621fd1a1ce77ff/scripts/validate/format.py) | `549fabe7ae8938968e2fe3786e621fd1a1ce77ff` | Matheus Felipe | [MIT](licenses/public-apis_public-apis.txt) |
| `kubernetes_boilerplate` | Check licence headers | [kubernetes/kubernetes: hack/boilerplate/boilerplate.py](https://github.com/kubernetes/kubernetes/blob/9480e9938fca1537028d590d2e266f0b73108c19/hack/boilerplate/boilerplate.py) | `9480e9938fca1537028d590d2e266f0b73108c19` | Eric Paris | [Apache-2.0](licenses/kubernetes_kubernetes.txt) |
| `datatools_csv_to_json` | Convert CSV to JSON lines | [clarkgrubb/data-tools: data_tools/csv_to_json.py](https://github.com/clarkgrubb/data-tools/blob/9a6f7d2c788c8327e5d7fef5ef09e2beaef15770/data_tools/csv_to_json.py) | `9a6f7d2c788c8327e5d7fef5ef09e2beaef15770` | Clark Grubb | [MIT](licenses/clarkgrubb_data-tools.txt) |
| `datatools_date_seq` | Print a sequence of dates | [clarkgrubb/data-tools: data_tools/date_seq.py](https://github.com/clarkgrubb/data-tools/blob/9a6f7d2c788c8327e5d7fef5ef09e2beaef15770/data_tools/date_seq.py) | `9a6f7d2c788c8327e5d7fef5ef09e2beaef15770` | Clark Grubb | [MIT](licenses/clarkgrubb_data-tools.txt) |
| `datatools_join_tsv` | Join two TSV files | [clarkgrubb/data-tools: data_tools/join_tsv.py](https://github.com/clarkgrubb/data-tools/blob/9a6f7d2c788c8327e5d7fef5ef09e2beaef15770/data_tools/join_tsv.py) | `9a6f7d2c788c8327e5d7fef5ef09e2beaef15770` | Clark Grubb | [MIT](licenses/clarkgrubb_data-tools.txt) |
| `swift_counters_to_sql` | Load optimizer counters into SQLite | [swiftlang/swift: utils/optimizer_counters_to_sql.py](https://github.com/swiftlang/swift/blob/6228f6664b2322eb531f7f50b416650618600585/utils/optimizer_counters_to_sql.py) | `6228f6664b2322eb531f7f50b416650618600585` | Roman Levenstein | [Apache-2.0](licenses/swiftlang_swift.txt) |
| `node_gypi_to_gn` | Convert a .gypi file to GN | [nodejs/node: tools/gypi_to_gn.py](https://github.com/nodejs/node/blob/ff3476cae8c6f2b1bd40dc6e196156275b8e94a5/tools/gypi_to_gn.py) | `ff3476cae8c6f2b1bd40dc6e196156275b8e94a5` | The Chromium Authors, added by Cheng Zhao | [BSD-3-Clause](licenses/chromium.txt) |
| `circuitpython_msgfmt` | Compile .po files to .mo | [adafruit/circuitpython: tools/msgfmt.py](https://github.com/adafruit/circuitpython/blob/d80747f21307ef1f1e557e46dde9a5e31b607de6/tools/msgfmt.py) | `d80747f21307ef1f1e557e46dde9a5e31b607de6` | Martin v. Löwis (CPython), adapted by MicroDev | [PSF-2.0](licenses/python_cpython.txt) |
| `micropython_verifygitlog` | Check commit messages | [micropython/micropython: tools/verifygitlog.py](https://github.com/micropython/micropython/blob/8901e00870844386bdd15d3f724379e282b470d1/tools/verifygitlog.py) | `8901e00870844386bdd15d3f724379e282b470d1` | stijn | [MIT](licenses/micropython_micropython.txt) |
| `bioplayground_guess_encoding` | Guess the quality encoding of FASTQ data | [brentp/bio-playground: reads-utils/guess-encoding.py](https://github.com/brentp/bio-playground/blob/1982a222328bca7b675dedaa3887600a7d3dad74/reads-utils/guess-encoding.py) | `1982a222328bca7b675dedaa3887600a7d3dad74` | Brent Pedersen | [MIT](licenses/brentp_bio-playground.txt) |
| `arrow_pack_corpus` | Pack files into a zip by their hash | [apache/arrow: cpp/build-support/fuzzing/pack_corpus.py](https://github.com/apache/arrow/blob/a337e219134043561658c4a8e2ced3ed630dff78/cpp/build-support/fuzzing/pack_corpus.py) | `a337e219134043561658c4a8e2ced3ed630dff78` | Antoine Pitrou | [Apache-2.0](licenses/apache_arrow.txt) |
| `grpc_namespace_qualifiers` | Remove redundant C++ namespace qualifiers | [grpc/grpc: tools/distrib/check_redundant_namespace_qualifiers.py](https://github.com/grpc/grpc/blob/1ff4f0ebdd639e3f988952057fdf3bb17d4a4e9d/tools/distrib/check_redundant_namespace_qualifiers.py) | `1ff4f0ebdd639e3f988952057fdf3bb17d4a4e9d` | Craig Tiller | [Apache-2.0](licenses/grpc_grpc.txt) |
| `awesome_pretty_csv` | Print CSV as an aligned table | [hastagAB/Awesome-Python-Scripts: Pretty-CSV/pretty-csv.py](https://github.com/hastagAB/Awesome-Python-Scripts/blob/2b1c3aff23759a26a960ab7819a2a36924a2ca71/Pretty-CSV/pretty-csv.py) | `2b1c3aff23759a26a960ab7819a2a36924a2ca71` | Izra Faturrahman | [MIT](licenses/hastagAB_Awesome-Python-Scripts.txt) |

Notes on licences:

- `circuitpython_msgfmt` is a CPython file with an SPDX header for PSF-2.0. The
  licence text is the one from CPython.
- `node_gypi_to_gn` carries its own BSD licence from Chromium in the file header.
  `licenses/chromium.txt` is a copy of that header.
- Swift uses Apache-2.0 with the Runtime Library Exception.
- Arrow and gRPC have a NOTICE file. Both are in `licenses/`.

SHA-256 of the copies:

```text
103e18c5d4a0d24d3c0da99d1eaee3cbf11bb74430d10c4f7b0fef0ad3dc19c3  cpython_diff/script.py
0071503614d8ab66fb51278f60573153fe8694e2de8bcf3f10ea955355368734  cpython_md5sum/script.py
79afa4e2ef0cfca510d852a2a0e22ff15c0e5a0455a9d4f416f9761cd548c6d9  cpython_reindent/script.py
6ee9217c93e6f5585bf83a86d7e2fc798f0eac6234fd9a361e0391b44cca84da  cpython_byext/script.py
9855ee2bcce1386dc1ceb3b8cb8b584a3bd70dc69c82a59c7180a2889d846796  precommit_pretty_format_json/script.py
6c8154da51226e5857b90e937b969a2ce94c402a6f0ccc473fcc3e7a140fd211  precommit_requirements_fixer/script.py
52ed036c6590acadeef95d167b9a5e2aff3a4c42dafc59dff96c0b7e0f71fa37  precommit_debug_statements/script.py
bb26923e88e8d827ac9f5adfcaa1a204cb7aca0c63282803d07a4b5cb2419550  realpython_sha1sum/script.py
1b80563773b6662ae2ae9ffb805e558ec5b04df55dd8bad19cad36b35cb8ef7e  geekcomputers_batch_rename/script.py
bb066f42df5c7b1314c861601feb418cc33aa29af9aa2996b3bf5f4374a13f6c  geekcomputers_time_delta/script.py
559a6c30c7e61b51d280d450f0b1a24f10e66a2d23365b481d0925413f41d18d  eliben_history_histogram/script.py
5701b880af4eac6041d9b1aef1cd890f55d5f9518e2027894ada7b06c84e28a9  norvig_lispy/script.py
5350ec136fbbcdca859b472d6f21e2a684c3f8b9ad5768343d282f175c012c5c  publicapis_format/script.py
e45c6b241a6cffaf8b7af633cb8690e47663f6ab7fb1522eb5bf602cce94319f  kubernetes_boilerplate/script.py
49f2b7eb82ee8c1ba49c9d00034ec978bce541286d13bb2d2a0f18a0316cc6db  datatools_csv_to_json/script.py
2ba534c8c0a3d109afad6e3f86aff7aec1a141727b4e9b3454bd0df2a168cd4d  datatools_date_seq/script.py
ed6f5c24a18d51cfca73dda44579c7ddf2869b871a907cebdf6e5d0ed8cbe50a  datatools_join_tsv/script.py
f2036021fd0075e208a10b5e390f9f325a751ef14ae17641a39702bd55bebed0  swift_counters_to_sql/script.py
44a56d78833be7b1537085cf3eca65ad03ec83b8a6c4703956758def84f9800a  node_gypi_to_gn/script.py
55615f202615fea2b98477d2983c7b0fbac254a3203c7e0d4a870d1233265c48  circuitpython_msgfmt/script.py
22512784e485abc0142388eeb8407c8e27e16a88fbd1d0c6fb990985d4a4c7ae  micropython_verifygitlog/script.py
230d9a239e6289da8a5c1823841dcd20f55147643ab70c19d86533b641da8cb1  bioplayground_guess_encoding/script.py
58fb5e7a5a41319b37cd61c91a709f9c4851f6c4f47e5a9bb8fba0a0bb12a107  arrow_pack_corpus/script.py
67b0f1bf1350132a5e4fa80aa3f33a60566733cc33519ca7fd8470bc97e36f26  grpc_namespace_qualifiers/script.py
103978ccf4b790bc6a4cb4b6ae406a7bca6a13acaa2eac501e043d73b4d90366  awesome_pretty_csv/script.py
```

### Read and rejected

These scripts were read in full and left out:

- MicroPython `tools/dfu.py`: the header says LGPL.
- geekcomputers `duplicate_file_finder.py` and wasmerio `csv_to_ndjson.py`: the output contains absolute paths.
- ESP-IDF `tools/err_codes_to_c.py`: writes the current year.
- CPython `queens.py`, Real Python `val_type_dc.py` and `seq_regex.py`: demos rather than tools.
- pre-commit `string_fixer.py`: the corpus already has two tools that parse Python source.
- Others were fine but too similar to a script that is included.

## New scripts

Written for this corpus by Claude Opus 5.6 in December 2026, for Python 3.12 and
the standard library. They have the same licence as Kipferl.

| Script | What it does |
|---|---|
| `backup_rotate` | Create a compressed backup of a directory and delete old backups. |
| `changelog` | Generate a changelog from conventional commits. |
| `config_merge` | Merge configuration files (TOML, JSON, INI) and print the result. |
| `cron_explain` | Explain a cron expression and list its next run times. |
| `csv_join` | Join two CSV files on one or more columns. |
| `env_check` | Check a .env file against .env.example. |
| `expense_report` | Turn a CSV export of bank transactions into a monthly report. |
| `find_duplicates` | Find files with identical content below one or more directories. |
| `git_report` | Print an activity report for a git repository. |
| `hash_files` | Hash many files in parallel, and verify them later against a manifest. |
| `ics_agenda` | Print an agenda from iCalendar files. |
| `job_runner` | Run shell jobs from a TOML file concurrently, respecting dependencies. |
| `json_diff` | Show the structural difference between two JSON documents. |
| `jsonl_query` | Filter, sort and aggregate JSON lines. |
| `log_summary` | Summarize a web server access log in combined format. |
| `md_links` | Check local links and anchors in Markdown files. External URLs are only counted. |
| `render_template` | Render text templates with ${name} placeholders from JSON or key=value data. |
| `retry_command` | Run a command and retry it with exponential backoff until it succeeds. |
| `semver_bump` | Bump the version in pyproject.toml, package.json or a VERSION file. |
| `setup_wizard` | Ask a few questions and write a project configuration file. |
| `slug_rename` | Rename files to clean, URL friendly names. Can undo the last run. |
| `text_table` | Format CSV, TSV or JSON lines from stdin or a file as a text table. |
| `timetrack` | A small time tracker that stores its data in SQLite. |
| `todo_scan` | List TODO, FIXME and similar comments in a source tree. |
| `tree_view` | Print a directory as a tree, similar to the tree command. |
