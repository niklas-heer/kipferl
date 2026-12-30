use super::analysis::{Kind, Origin, Verdict, analyze};
use super::support::Support;
use super::{Lines, compiler_error};

const STATUS: &[u8] = include_bytes!("../../tests/fixtures/conformance-status.json");

fn support() -> Support {
    Support::parse(STATUS).expect("fixture")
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
        ["2:9 unsupported syntax.FormattedValue.debug-specifier"]
    );
    assert_eq!(
        check("match x:\n    case {'a': n}: pass\n"),
        ["2:10 unsupported syntax.MatchMapping"]
    );
    let large = "syntax.Constant.int-over-64-bits";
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
    let support = Support::parse(b"").expect("empty data");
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
    assert!(Support::parse(br#"{"schema": 2, "cpython": "3.12", "symbols": {}}"#).is_err());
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
    assert_eq!(compiler_error(output), Some((4, "expected statement end")));
    assert_eq!(compiler_error("cannot start runtime"), None);
}
