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
        ["3:14 unknown subprocess.CompletedProcess.stdout"]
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
            "5:12 unsupported asyncio"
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
        [
            "1:12 unsupported syntax.ClassDef.builtin-base",
            "1:12 different builtins.map"
        ]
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

#[test]
fn annotations_count_where_python_evaluates_them() {
    let evaluated = "\
import os
def f(a: os.fork, *b: os.fork) -> os.fork:
    local: os.fork = 1
    self.member: os.fork = 1
    class Inner:
        member: os.fork
    def inner(c: os.fork): pass
class A:
    member: os.fork = 1
top: os.fork
text: 'os.fork'
";
    assert_eq!(
        check(evaluated),
        [
            "2:13 unsupported os.fork",
            "2:26 unsupported os.fork",
            "2:38 unsupported os.fork",
            "6:20 unsupported os.fork",
            "7:21 unsupported os.fork",
            "9:16 unsupported os.fork",
            "10:9 unsupported os.fork",
        ]
    );
    assert_eq!(
        check(&format!("from __future__ import annotations\n{evaluated}")),
        ["1:24 unsupported __future__.annotations"]
    );
    // The value of a local variable still counts.
    assert_eq!(
        check("import os\ndef f():\n    x: int = os.fork()\n"),
        ["3:17 unsupported os.fork"]
    );
}

#[test]
fn rules_of_python_are_not_gaps_in_kipferl() {
    let invalid = |message: &str| {
        let first = std::cell::Cell::new(true);
        rejected("x = 1\ny = 2\n", &|_| {
            Ok(first.replace(false).then(|| (1, message.to_owned())))
        })
        .expect("compile")[0]
            .is_invalid
    };
    for message in [
        "'return' outside function",
        "'yield' inside list comprehension",
        "duplicate argument 'a' in function definition",
        "name 'x' is used prior to global declaration",
        "no binding for nonlocal 'x' found",
    ] {
        assert!(invalid(message), "{message}");
    }
    for message in [
        "invalid syntax",
        "'await' is not supported by Kipferl yet",
        "too many nested expressions",
        "name 'x' is odd",
    ] {
        assert!(!invalid(message), "{message}");
    }
}

#[test]
fn a_missing_nonlocal_after_a_replacement_proves_nothing() {
    let answers = std::cell::RefCell::new(vec![
        (2, "no binding for nonlocal 'x' found".to_owned()),
        (1, "bad".to_owned()),
    ]);
    let found = rejected("x = 1\ny = 2\n", &|_| Ok(answers.borrow_mut().pop())).expect("compile");
    let invalid: Vec<_> = found.iter().map(|rejected| rejected.is_invalid).collect();
    assert_eq!(invalid, [false, false]);
}

/// Deletes the directory of one test.
struct Directory(std::path::PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_script_is_checked_with_exactly_the_files_that_build_packs() {
    let root = std::env::temp_dir().join(format!("kipferl-check-files-{}", std::process::id()));
    std::fs::create_dir(&root).expect("directory");
    let directory = Directory(root.canonicalize().expect("directory"));
    for (name, source) in [
        ("kipferl.json", r#"{"entry": "src/app.py"}"#),
        (
            "src/app.py",
            "import pkg.deep.mod\nfrom shared import names\ntry:\n    import late\nexcept ImportError: pass\n",
        ),
        ("src/pkg/__init__.py", "import from_init\n"),
        ("src/pkg/deep/__init__.py", "from .. import sibling\n"),
        ("src/pkg/deep/mod.py", "import near\nx = 42\n"),
        ("src/pkg/sibling.py", ""),
        // `near` means the file of the script, not the one next to `mod`.
        ("src/pkg/deep/near.py", "print('not packed')\n"),
        ("src/near.py", ""),
        ("src/from_init.py", ""),
        ("src/late.py", ""),
        ("shared/__init__.py", ""),
        ("shared/names.py", ""),
        ("unused.py", ""),
        ("src/unused.py", ""),
    ] {
        let path = directory.0.join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("directory");
        std::fs::write(path, source).expect("file");
    }
    let payload = crate::bundle::build(&directory.0.join("src/app.py"), &[])
        .expect("bundle")
        .v2_payload;
    let mut packed: Vec<_> = payload
        .modules
        .into_iter()
        .map(|module| module.filename)
        .chain(std::iter::once(payload.entry_filename))
        .collect();
    packed.sort();
    let options = super::Options {
        path: Some("src/app.py".to_owned()),
        ..super::Options::default()
    };
    let report = super::check(&options, &directory.0).expect("report");
    assert_eq!(report.files, packed);
    assert_eq!(packed.len(), 10, "{packed:?}");
}

/// The class findings of `source`, whose names must all be in the real data.
fn check_classes(source: &str) -> Vec<String> {
    let support = super::embedded().expect("data");
    analyze(source, &support, &|_| Origin::Elsewhere)
        .findings
        .into_iter()
        .filter(|finding| finding.name.starts_with("syntax.ClassDef"))
        .map(|finding| {
            let name = finding.name.replace("syntax.ClassDef.", "");
            format!("{:?} {name}: {}", finding.verdict, finding.reason)
        })
        .collect()
}

#[test]
fn several_bases_and_metaclasses_are_reported() {
    // The same classes as in crates/kipferl-runtime/tests/class_bases.rs.
    for (source, names) in [
        (
            "class A: pass\nclass B: pass\nclass C(A, B): pass",
            "A and B",
        ),
        (
            "from abc import ABC\nclass A: pass\nclass C(A, ABC): pass",
            "A and ABC",
        ),
        (
            "from enum import Enum\nclass C(str, Enum): RED = 'r'",
            "str and Enum",
        ),
        (
            "class C(KeyError, AttributeError): pass",
            "KeyError and AttributeError",
        ),
        (
            "class E(Exception): pass\nclass C(E, ValueError): pass",
            "E and ValueError",
        ),
        (
            "from typing import TypedDict\nclass A(TypedDict): x: int\nclass B: pass\nclass C(A, B): pass",
            "A and B",
        ),
    ] {
        let found = check_classes(source);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(
            found[0].starts_with("Unsupported several-bases") && found[0].contains(names),
            "{found:?}"
        );
    }
    for source in [
        "class M: pass\nclass C(metaclass=M): pass",
        "class C(metaclass=lambda *arguments: 1): pass",
    ] {
        let found = check_classes(source);
        assert_eq!(found.len(), 1, "{source}\n{found:?}");
        assert!(found[0].starts_with("Unsupported metaclass"), "{found:?}");
    }
    let unclear = check_classes("from other import A\nclass B: pass\nclass C(A, B): pass");
    assert!(
        unclear[0].starts_with("Unknown several-bases"),
        "{unclear:?}"
    );
}

#[test]
fn bases_that_add_nothing_are_not_reported() {
    for source in [
        "class A: pass\nclass B(A): pass\nclass C(B, A, object): pass",
        "from abc import ABC\nclass A(ABC): pass\nclass C(A, ABC): pass",
        "from abc import ABC\nfrom typing import Generic, TypeVar\nclass C(ABC, Generic[TypeVar('T')]): pass",
        "import typing\nclass C(typing.Protocol, typing.Generic[1]): pass",
        "from typing import Generic, NamedTuple\nclass C(NamedTuple, Generic[1]): x: int",
        "from typing import TypedDict\nclass A(TypedDict): x: int\nclass B(TypedDict): y: int\nclass C(A, B): pass",
        "class E(FileNotFoundError): pass\nclass C(E, OSError): pass",
        "class C(metaclass=type): pass",
        "class C(A, metaclass=type, option=1): pass",
        "class A(A, B): pass\nclass C(*bases): pass".trim_start_matches("class A(A, B): pass\n"),
    ] {
        assert_eq!(check_classes(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_branch_that_kipferl_takes_is_not_guarded() {
    let import = |condition: &str| {
        check(&format!(
            "import sys, os\nif {condition}:\n    import asyncio\nelse:\n    import threading\n"
        ))
    };
    let first = [
        "3:12 unsupported asyncio",
        "5:12 unsupported threading (guarded)",
    ];
    let second = [
        "3:12 unsupported asyncio (guarded)",
        "5:12 unsupported threading",
    ];
    let both = ["3:12 unsupported asyncio", "5:12 unsupported threading"];
    let neither = [
        "3:12 unsupported asyncio (guarded)",
        "5:12 unsupported threading (guarded)",
    ];
    for (condition, expected) in [
        ("sys.version_info >= (3, 10)", first),
        ("sys.version_info > (3, 12)", first),
        ("sys.version_info[:2] == (3, 12)", first),
        ("sys.version_info[0] == 3", first),
        ("sys.version_info.major >= 3", first),
        ("sys.version_info >= (3, 13)", second),
        ("sys.version_info < (3,)", second),
        ("sys.version_info[0] == 2", second),
        ("not sys.version_info >= (3, 10)", second),
        ("sys.platform == 'win32'", second),
        ("sys.platform != 'win32'", first),
        ("sys.platform in ('win32', 'cygwin')", second),
        ("sys.platform.startswith('win')", second),
        ("os.name == 'posix'", first),
        // Kipferl runs on both systems.
        ("sys.platform == 'linux'", both),
        ("sys.version_info >= (3, 8) and ready", both),
        ("sys.version_info < (3, 8) and ready", second),
        ("sys.version_info >= (3, 8) or ready", first),
        ("hasattr(os, 'fork')", neither),
        (
            "sys.version_info >= (3, 8) and hasattr(os, 'fork')",
            neither,
        ),
        ("sys.version_info >= needed", neither),
        ("ready", both),
    ] {
        assert_eq!(import(condition), expected, "{condition}");
    }
    assert_eq!(
        check(
            "import sys\nif sys.version_info < (3, 8):\n    import asyncio\nelif sys.version_info < (3, 14):\n    import threading\nelse:\n    import decimal\n"
        ),
        [
            "3:12 unsupported asyncio (guarded)",
            "5:12 unsupported threading",
            "7:12 unsupported decimal (guarded)"
        ]
    );
}

#[test]
fn special_methods_that_are_never_called_are_reported() {
    assert_eq!(
        check(
            "class A:\n    def __setattr__(self, name, value): pass\n    def __get__(self, a, b): pass\n    def __set__(self, a, b): pass\n    def __init__(self): pass\n"
        ),
        [
            "2:9 unsupported builtins.object.__setattr__.override-is-called",
            "3:9 unsupported syntax.Attribute.calls-get-of-a-descriptor",
            "4:9 unsupported syntax.Attribute.calls-get-set-and-delete-of-a-descriptor",
        ]
    );
    assert_eq!(check("def __setattr__(name): pass\n"), Vec::<String>::new());
}

#[test]
fn large_whole_numbers_are_found_in_every_spelling() {
    for source in [
        "x = (-1) << 64\n",
        "x = -1 << 64\n",
        "x = 1 << 63\n",
        "x = 3 << 62\n",
        "x = 2 ** 63\n",
        "x = -(2 ** 63)\n",
        "x = -3 ** 50\n",
        "x = 9223372036854775807 + 1\n",
        "x = 4294967296 * 4294967296\n",
        "x = 9223372036854775808\n",
        "x = 1 << 1000000000000\n",
    ] {
        assert_eq!(check(source).len(), 1, "{source}{:?}", check(source));
    }
    for source in [
        "x = -9223372036854775808\n",
        "x = -1 << 63\n",
        "x = 1 << 62\n",
        "x = 0 << 1000000000000\n",
        "x = 1 ** 1000000000000\n",
        "x = (-1) ** 1000000000001\n",
        "x = 2 ** -1\n",
        "x = 7 // 0\n",
        "x = 1 << -1\n",
    ] {
        assert_eq!(check(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_member_with_a_common_name_is_not_guessed() {
    // `path` exists on many objects, and a group of exceptions is missing itself.
    assert_eq!(
        check("def f(thing):\n    return thing.path, thing.derive()\n"),
        Vec::<String>::new()
    );
}

#[test]
fn a_known_failure_is_attached_only_to_its_own_name() {
    let support = support();
    let reasons = |name: &str| support.get(name).expect("entry").reasons.clone();
    // The case has two names and does not say which one the reason is about.
    assert_eq!(reasons("re.search"), Vec::<String>::new());
    assert_eq!(reasons("re.VERBOSE"), Vec::<String>::new());
    assert_eq!(reasons("pathlib.Path.stat"), Vec::<String>::new());
    assert_eq!(reasons("gzip.compress"), Vec::<String>::new());
    assert_eq!(reasons("gzip.decompress"), ["another error text"]);
}

#[test]
fn scripts_that_run_cause_no_false_alarm() {
    // The conformance suite runs these scripts and records which ones behave
    // as in CPython. Their verdict must not be "unsupported".
    let conformance = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let status = std::fs::read(conformance.join("status.json")).expect("status");
    let status: serde_json::Value = serde_json::from_slice(&status).expect("JSON");
    let corpus = status["corpus"].as_object().expect("corpus");
    let mut alarms = Vec::new();
    let mut checked = 0;
    for (name, _) in corpus.iter().filter(|(_, script)| script["passes"] == true) {
        let options = super::Options {
            path: Some("script.py".to_owned()),
            ..super::Options::default()
        };
        let directory = conformance.join("corpus").join(name);
        let report = super::check(&options, &directory).expect("report");
        checked += 1;
        alarms.extend(
            report
                .findings
                .into_iter()
                .filter(|finding| {
                    matches!(finding.status, Verdict::Unsupported | Verdict::Invalid)
                        && !finding.guarded
                })
                .map(|finding| format!("{name}:{} {}", finding.line, finding.reason)),
        );
    }
    assert!(checked > 0);
    assert_eq!(alarms, Vec::<String>::new());
}

/// What `ignored.rs` finds, with the last part of its name.
fn ignored(source: &str) -> Vec<String> {
    check(source)
        .into_iter()
        .filter_map(|found| {
            let (start, name) = found.rsplit_once(' ')?;
            let (_, name) = name.rsplit_once('.')?;
            [
                "del-method-runs-when-the-object-goes",
                "slots-refuse-other-attributes",
                "built-in-functions-are-not-bound",
                "precision-of-whole-numbers",
            ]
            .contains(&name)
            .then(|| format!("{start} {name}"))
        })
        .collect()
}

#[test]
fn every_del_method_with_something_to_do_is_reported() {
    let source = "\
class A:
    def __del__(self): self.close()
    class B:
        if True:
            def __del__(self):
                print(1)
class C:
    def close(self): print(1)
    __del__ = close
def make():
    class D:
        @log
        def __del__(self): print(1)
";
    assert_eq!(
        ignored(source),
        ["2:9", "5:17", "9:5", "13:13"]
            .map(|place| format!("{place} unsupported del-method-runs-when-the-object-goes"))
    );
    for source in [
        "def __del__(self): print(1)\n",
        "class A:\n    def __del__(self): pass\n",
        "class A:\n    def __del__(self):\n        'Nothing.'\n        return None\n",
        "class A:\n    __del__ = None\n",
        "class A:\n    def close(self): self.__del__()\n",
    ] {
        assert_eq!(ignored(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn slots_are_a_difference_where_python_refuses_other_attributes() {
    for source in [
        "class A:\n    __slots__ = ('x',)\n",
        "class A(object):\n    __slots__: tuple = ()\n",
        "from typing import NamedTuple\nclass A(NamedTuple):\n    __slots__ = ()\n",
        "from dataclasses import dataclass\n@dataclass(slots=True)\nclass A: pass\n",
        "class B:\n    __slots__ = ()\nclass A(B): __slots__ = 'x', 'y'\n",
        "from elsewhere import B\nclass A(B): __slots__ = 'x', 'y'\n",
    ] {
        let found = ignored(source);
        assert!(!found.is_empty(), "{source}");
        assert!(
            found
                .iter()
                .all(|found| found.ends_with(" different slots-refuse-other-attributes")),
            "{source}{found:?}"
        );
    }
    for source in [
        "class A:\n    __slots__ = ('x', '__dict__')\n",
        "class B: pass\nclass A(B): __slots__ = ('x',)\n",
        "class A(Exception): __slots__ = ('x',)\n",
        "from dataclasses import dataclass\n@dataclass(slots=False)\nclass A: pass\n",
        "@other(slots=True)\nclass A: pass\n",
    ] {
        assert_eq!(ignored(source), Vec::<String>::new(), "{source}");
    }
}

#[test]
fn a_built_in_function_is_reported_when_an_object_calls_it() {
    let method = "    def go(self): self.show('x')\n";
    // This fixture does not know the kind of `print`, so use the real data.
    let support = super::embedded().expect("data");
    let found = |source: &str| {
        analyze(source, &support, &|_| Origin::Elsewhere)
            .findings
            .iter()
            .filter(|finding| finding.name == super::ignored::BOUND_FUNCTION)
            .count()
    };
    assert_eq!(found(&format!("class A:\n    show = print\n{method}")), 1);
    for body in [
        "    show = staticmethod(print)\n",
        "    show = str\n",
        "    show: object = print\n",
        "    show = print\n    show = None\n",
        "    show = print\n    def __init__(self, show): self.show = show\n",
        "    show = lambda self, x: x\n",
    ] {
        assert_eq!(found(&format!("class A:\n{body}{method}")), 0, "{body}");
    }
    assert_eq!(
        found("class A:\n    show = print\n    @classmethod\n    def go(cls): cls.show('x')\n"),
        0
    );
    assert_eq!(found("class A:\n    show = print\nA.show('x')\n"), 0);
}

#[test]
fn only_a_precision_that_changes_a_whole_number_is_reported() {
    for format in ["%.3d", "a %% %s %-5.2x", "%(a).4i", "%+.2X"] {
        assert_eq!(ignored(&format!("'{format}' % x\n")).len(), 1, "{format}");
    }
    for format in [
        "%.2f", "%.3s", "%03d", "%.1d", "%05.3d", "%%.3d", "%.*d", "100%", "%(a", "%d.33d",
    ] {
        assert_eq!(
            ignored(&format!("'{format}' % x\n")),
            Vec::<String>::new(),
            "{format}"
        );
    }
    assert_eq!(ignored("print('%.3d')\n"), Vec::<String>::new());
}
