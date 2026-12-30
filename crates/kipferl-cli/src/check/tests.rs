use super::Lines;
use super::analysis::{Kind, Origin, Verdict, analyze};
use super::compiler::{Rejected, parse_error, rejected};
use super::support::Support;

const STATUS: &[u8] = include_bytes!("../../tests/fixtures/conformance-status.json");

fn support() -> Support {
    Support::parse(STATUS, None).expect("fixture")
}

/// `line:column verdict name`, with `(guarded)` where it applies.
fn check(source: &str) -> Vec<String> {
    let support = support();
    let lines = Lines::new(source);
    analyze(source, &support, &|name| match name {
        "helpers" => Origin::Local,
        "installed" => Origin::Package,
        _ => Origin::Elsewhere,
    })
    .findings
    .into_iter()
    .map(|finding| {
        let found = lines.locate(finding, "app.py");
        let guarded = if found.guarded { " (guarded)" } else { "" };
        format!(
            "{}:{} {} {}{guarded}",
            found.line,
            found.column,
            serde_json::to_value(found.status)
                .expect("status")
                .as_str()
                .unwrap_or_default(),
            found.name
        )
    })
    .collect()
}

#[test]
fn imports_and_aliases_lead_to_the_same_names() {
    assert_eq!(check("import os\nos.fork()\n"), ["2:4 unsupported os.fork"]);
    assert_eq!(
        check("import os as system\nleave = system.fork\n"),
        ["2:16 unsupported os.fork"]
    );
    assert_eq!(
        check("from os import fork as split, getcwd\nsplit()\n"),
        ["1:16 unsupported os.fork"]
    );
    assert_eq!(
        check("import os.path as p\np.basename('a')\n"),
        ["2:3 different os.path.basename"]
    );
    assert_eq!(
        check("from os import path\npath.basename('a')\n"),
        ["2:6 different os.path.basename"]
    );
    assert_eq!(check("from os import *\nfork()\n"), Vec::<String>::new());
}

#[test]
fn a_missing_module_is_reported_once_and_not_for_each_use() {
    assert_eq!(
        check(
            "import asyncio\nfrom concurrent.futures import ThreadPoolExecutor\nasyncio.run(1)\nThreadPoolExecutor()\n"
        ),
        ["1:8 unsupported asyncio", "2:6 unsupported concurrent"]
    );
    assert_eq!(
        check("import requests\nimport helpers\nimport installed\nimport os.nothing\n"),
        ["1:8 unsupported requests", "4:8 unsupported os.nothing"]
    );
}

#[test]
fn members_are_found_through_the_type_of_an_object() {
    for source in [
        "from pathlib import Path\nPath('.').rglob('*')\n",
        "from pathlib import Path\nroot = Path('.')\nroot.parent.rglob('*')\n",
        "from pathlib import Path\ndef f(root: Path):\n    (root / 'a').rglob('*')\n",
    ] {
        let found = check(source);
        assert_eq!(found.len(), 1, "{source}{found:?}");
        assert!(
            found[0].ends_with("unsupported pathlib.Path.rglob"),
            "{found:?}"
        );
    }
    assert_eq!(
        check(
            "import subprocess\nresult = subprocess.run(['ls'])\nprint(result.stdout, result.returncode)\n"
        ),
        ["3:14 unsupported subprocess.CompletedProcess.stdout"]
    );
    assert_eq!(check("'a'.casefold()\n'a'.upper().casefold()\n").len(), 2);
}

#[test]
fn a_name_with_several_meanings_is_not_guessed() {
    // `root` may be a string. The method name alone gives a hint, not a verdict.
    assert_eq!(
        check("from pathlib import Path\nroot = Path('.')\nroot = make()\nroot.rglob('*')\n"),
        ["4:6 unknown pathlib.Path.rglob"]
    );
    // A program's own method with that name is none of our business.
    assert_eq!(
        check("class Tree:\n    def rglob(self): pass\ndef f(tree):\n    tree.rglob()\n"),
        Vec::<String>::new()
    );
    // A local definition hides the builtin and the module.
    assert_eq!(
        check("import os\ndef memoryview(x): return x\nmemoryview(1)\ndef f(os):\n    os.fork()\n"),
        Vec::<String>::new()
    );
    // A class body does not provide names for its methods.
    assert_eq!(
        check("class A:\n    memoryview = 1\n    def f(self):\n        return memoryview(b'')\n"),
        ["4:16 unsupported builtins.memoryview"]
    );
}

#[test]
fn names_that_refer_to_themselves_keep_their_type_and_cost_little() {
    let mut source = "text = ''\nother = ''\n".to_owned();
    for _ in 0..200 {
        source.push_str("text = text + other\nother = other + text\n");
    }
    source.push_str("text.casefold()\n");
    assert_eq!(check(&source), ["403:6 unsupported builtins.str.casefold"]);
    assert_eq!(check("x = x\nx.casefold()\n").len(), 1);
}

#[test]
fn arguments_are_checked_where_they_are_passed() {
    assert_eq!(
        check(
            "import subprocess\nsubprocess.run(['ls'], capture_output=True)\nsubprocess.run(['ls'], text=True, check=True)\n"
        ),
        [
            "3:24 unsupported subprocess.run(text=)",
            "3:35 unsupported subprocess.run(check=)"
        ]
    );
    assert_eq!(
        check("import subprocess\nsubprocess.run(['ls'], **options)\n"),
        ["2:24 unknown subprocess.run"]
    );
    assert_eq!(
        check("open('a', encoding='utf-8')\n"),
        ["1:11 unsupported builtins.open(encoding=)"]
    );
}

#[test]
fn language_features_are_named() {
    assert_eq!(
        check("def f():\n    x = 1\n    def g():\n        nonlocal x\n"),
        ["4:9 unsupported syntax.Nonlocal"]
    );
    // One finding for the function, not one for each await in it.
    assert_eq!(
        check("@wrap\nasync def f():\n    async with a as b:\n        await b\n"),
        ["2:11 unsupported syntax.AsyncFunctionDef"]
    );
    assert_eq!(
        check("x = 1\nprint(f'{x=} {x}')\n"),
        ["2:9 unsupported syntax.FormattedValue.equals-sign-shows-expression"]
    );
    assert_eq!(
        check("match x:\n    case {'a': n}: pass\n"),
        ["2:10 unsupported syntax.MatchMapping.captures-values"]
    );
    let large = "builtins.int.keeps-values-over-64-bits";
    for (source, expected) in [
        ("x = 9223372036854775807\n", 0),
        ("x = 9223372036854775808\n", 1),
        ("x = 2**62\n", 0),
        ("x = 2**63\n", 1),
        ("x = 1 << 62\n", 0),
        ("x = 1 << 64\n", 1),
        ("x = 2**-1\n", 0),
        ("x = 1**1000\n", 0),
    ] {
        let found = check(source);
        assert_eq!(found.len(), expected, "{source}{found:?}");
        assert!(found.iter().all(|text| text.ends_with(large)));
    }
}

#[test]
fn code_that_handles_a_gap_is_marked() {
    assert_eq!(
        check("try:\n    import asyncio\nexcept ImportError:\n    asyncio = None\n"),
        ["2:12 unsupported asyncio (guarded)"]
    );
    assert_eq!(
        check("try:\n    import asyncio\nexcept ValueError:\n    pass\n"),
        ["2:12 unsupported asyncio"]
    );
    assert_eq!(
        check(
            "import sys\nif sys.platform == 'win32':\n    import msvcrt\nelse:\n    import asyncio\n"
        ),
        [
            "3:12 unsupported msvcrt (guarded)",
            "5:12 unsupported asyncio (guarded)"
        ]
    );
    assert_eq!(
        check("import os\nif hasattr(os, 'fork'):\n    os.fork()\n"),
        ["3:8 unsupported os.fork (guarded)"]
    );
    assert_eq!(
        check("from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    import asyncio\n"),
        Vec::<String>::new()
    );
    // Kipferl does not evaluate annotations.
    assert_eq!(
        check(
            "import typing\ndef f(x: typing.Protocol) -> typing.Protocol:\n    y: typing.Protocol = x\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn what_only_the_running_program_knows_is_unknown() {
    assert_eq!(
        check(
            "import importlib\nimportlib.import_module(name)\nimportlib.import_module('asyncio')\n"
        ),
        [
            "2:1 unknown importlib.import_module",
            "3:1 unsupported asyncio"
        ]
    );
    assert_eq!(
        check(
            "import os\nexec(code)\ngetattr(os, name)\ngetattr(os, 'fork')\ngetattr(os, 'fork', None)\n"
        ),
        [
            "2:1 unknown builtins.exec",
            "3:1 unknown builtins.getattr",
            "4:1 unsupported os.fork",
            "5:1 unsupported os.fork (guarded)"
        ]
    );
    assert_eq!(
        check("import os\nos.new_in_python_3_14()\n"),
        ["2:4 unknown os.new_in_python_3_14"]
    );
}

#[test]
fn kipferl_modules_are_checked_against_their_stubs() {
    assert_eq!(
        check(
            "import tui\ntui.table([['a']], headers=True)\ntui.table([['a']], colour='red')\ntui.sparkle()\n"
        ),
        [
            "3:20 unsupported tui.table(colour=)",
            "4:5 unsupported tui.sparkle"
        ]
    );
}

#[test]
fn only_the_first_syntax_error_counts_and_newer_syntax_is_invalid() {
    assert_eq!(check("x = (\nimport asyncio\n").len(), 1);
    assert_eq!(check("import asyncio\nx = t'hi'\n"), ["2:5 invalid syntax"]);
    assert_eq!(
        check("type A = int\nprint(f'{'a'}')\n"),
        ["1:1 unsupported syntax.TypeAlias"]
    );
}

#[test]
fn suggestions_never_name_something_that_is_missing() {
    let support = support();
    let suggest = |source: &str| {
        analyze(source, &support, &|_| Origin::Elsewhere)
            .findings
            .into_iter()
            .next()
            .and_then(|finding| finding.suggestion)
            .unwrap_or_default()
    };
    // urllib.request is missing in the fixture, so the second choice wins.
    assert_eq!(suggest("import requests\n"), "Use http.client.");
    assert!(suggest("import humanize\n").contains("kipferl add humanize"));
    assert_eq!(suggest("import os\nos.fork()\n"), "");
}

#[test]
fn the_number_of_positional_arguments_is_checked() {
    assert_eq!(
        check("d = {}\nd.pop('a')\nd.pop('a', None)\n"),
        ["3:1 unsupported builtins.dict.pop"]
    );
    // The object itself is the first argument here, and `*rest` is unknown.
    assert_eq!(
        check("d = {}\ndict.pop(d, 'a')\nd.pop(*rest)\n"),
        Vec::<String>::new()
    );
}

#[test]
fn files_and_module_objects_have_known_classes() {
    assert_eq!(
        check("import sys\nsys.stdout.reconfigure()\n"),
        ["2:12 unsupported sys.TextIO.reconfigure"]
    );
    assert_eq!(
        check("from sys import stdout\nstdout.reconfigure()\n"),
        ["2:8 unsupported sys.TextIO.reconfigure"]
    );
    assert_eq!(
        check("with open('a') as f:\n    f.reconfigure()\n"),
        ["2:7 unsupported builtins.TextFile.reconfigure"]
    );
    assert_eq!(
        check("open('a', mode='rb').peek()\n"),
        ["1:22 unsupported builtins.BinaryFile.peek"]
    );
}

#[test]
fn what_a_class_is_matters_only_where_it_stands_for_itself() {
    assert_eq!(check("print(map(str, [1]))\n"), Vec::<String>::new());
    assert_eq!(
        check("isinstance(1, (str, map))\n"),
        ["1:21 different builtins.map"]
    );
    assert_eq!(
        check("class Mine(map):\n    pass\n"),
        ["1:12 different builtins.map"]
    );
}

/// Stands for a compiler that knows no `BAD` and stops at the first one.
fn find_bad(source: &str) -> Vec<Rejected> {
    rejected(source, &|text| {
        assert_eq!(text.lines().count(), source.lines().count(), "{text}");
        ruff_python_parser::parse_module(text).expect("replacements are valid Python");
        let line = text.lines().position(|line| line.contains("BAD"));
        Ok(line.map(|line| (line.saturating_add(1), "bad".to_owned())))
    })
    .expect("compile")
}

#[test]
fn every_statement_that_the_compiler_rejects_is_found() {
    let source = "\
@wrap(BAD)
def f(a,
      b=1):
    if BAD: return 1
    for x in y:
        z = [
            BAD,
        ]
        break
    else:
        pass
    try:
        ok()
    # why
    except BAD:
        return 2
    finally:
        class A(BAD):
            text = 'BAD'
    while a: BAD; b
";
    let found = find_bad(source);
    let lines: Vec<_> = found.iter().map(|rejected| rejected.line).collect();
    assert_eq!(lines, [1, 4, 6, 12, 18, 19, 20]);
    assert_eq!(
        found[3].lines.iter().copied().collect::<Vec<_>>(),
        [12, 14, 15, 17]
    );
    assert!(find_bad("x = 1\n").is_empty());
}

#[test]
fn a_compile_error_that_stays_is_reported_once() {
    let found = rejected("x = 1\n", &|_| Ok(Some((1, "no".to_owned())))).expect("compile");
    assert_eq!(found.len(), 2);
}

#[test]
fn statements_that_need_a_coroutine_are_marked() {
    let found = find_bad("async def f():\n    await BAD\n    BAD\n");
    let marks: Vec<_> = found.iter().map(|rejected| rejected.is_async).collect();
    assert_eq!(marks, [true, false]);
}

#[test]
fn a_status_file_without_kinds_takes_them_from_the_embedded_data() {
    let bare = br#"{"schema": 1, "python": "3.12", "symbols": {
        "os": {"status": "untested"}, "os.getcwd": {"status": "missing"}}}"#;
    let support = Support::parse(bare, Some(&support())).expect("status");
    let result = analyze("import os\nos.getcwd()\n", &support, &|_| Origin::Elsewhere);
    assert_eq!(result.findings.len(), 1);
}

#[test]
fn known_failures_explain_a_difference() {
    let entry = support();
    let entry = entry.get("os.path.basename").expect("entry");
    assert_eq!(entry.reasons, ["rejects a Path"]);
}

#[test]
fn a_part_of_a_missing_package_names_the_package() {
    assert_eq!(
        check("import asyncio.no_such_part\n"),
        ["1:8 unsupported asyncio"]
    );
    assert_eq!(
        check("from __future__ import annotations\n"),
        ["1:24 unsupported __future__.annotations"]
    );
}

#[test]
fn check_accepts_the_modules_that_build_accepts_and_no_others() {
    let support = super::embedded().expect("embedded data");
    let imported = |name: &str| {
        let source = if name == "__future__" {
            "from __future__ import annotations\n".to_owned()
        } else {
            format!("import {name}\n")
        };
        analyze(&source, &support, &|_| Origin::Elsewhere)
            .findings
            .iter()
            .all(|finding| finding.verdict != Verdict::Unsupported)
    };
    for (name, _) in crate::builtin_modules::MODULES {
        assert!(imported(name), "build accepts {name}, check does not");
    }
    for name in support.modules() {
        assert_eq!(
            imported(name),
            crate::builtin_modules::contains(name),
            "{name}"
        );
    }
}

#[test]
fn a_module_newer_than_the_measurement_is_untested_and_not_missing() {
    let old = br#"{"schema": 1, "python": "3.12", "symbols": {
        "shlex": {"kind": "module", "status": "missing"},
        "shlex.split": {"kind": "function", "status": "missing"},
        "asyncio": {"kind": "module", "status": "verified"}}}"#;
    let support = Support::parse(old, None).expect("status");
    let source =
        "import array2d\nimport shlex\nshlex.split('a')\narray2d.anything\nimport asyncio\n";
    let result = analyze(source, &support, &|_| Origin::Elsewhere);
    let found: Vec<_> = result
        .findings
        .iter()
        .map(|finding| (finding.verdict, finding.name.as_str()))
        .collect();
    assert_eq!(found, [(Verdict::Unsupported, "asyncio")]);
    assert!(result.untested.contains("shlex.split"));
}

#[test]
fn untested_names_are_counted_but_not_findings() {
    let support = support();
    let result = analyze("import os\nos.walk('.')\n", &support, &|_| {
        Origin::Elsewhere
    });
    assert!(result.findings.is_empty());
    assert!(result.untested.contains("os.walk"));
}

#[test]
fn without_data_an_import_is_unknown_and_kipferl_modules_still_work() {
    let support = Support::parse(b"", None).expect("empty data");
    let result = analyze("import os\nimport tui\ntui.nope()\n", &support, &|_| {
        Origin::Elsewhere
    });
    let found: Vec<_> = result
        .findings
        .iter()
        .map(|finding| (finding.verdict, finding.kind, finding.name.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (Verdict::Unknown, Kind::Module, "os"),
            (Verdict::Unsupported, Kind::Name, "tui.nope")
        ]
    );
    assert!(Support::parse(br#"{"schema": 2, "python": "3.12", "symbols": {}}"#, None).is_err());
}

#[test]
fn columns_count_characters() {
    assert_eq!(
        check("import os\nx = 'äöü🥐'; os.fork()\n"),
        ["2:16 unsupported os.fork"]
    );
}

#[test]
fn compiler_messages_are_understood() {
    let output = "Python syntax check failed (no application code was executed):\nTraceback (most recent call last):\n  File \"/tmp/x/0/source.py\", line 4\n    nonlocal x\nerror: Python syntax check failed for 'x' (no source was executed)\nSyntaxError: expected statement end\n";
    assert_eq!(
        parse_error(output),
        Some((4, "expected statement end".to_owned()))
    );
    assert_eq!(parse_error("cannot start runtime"), None);
}
