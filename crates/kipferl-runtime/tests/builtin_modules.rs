//! `kipferl build` and `kipferl check` know the runtime's modules from a list in
//! the CLI. This test derives that list from the runtime, so that a module can
//! neither be missing from it nor stay in it without being there.
//!
//! The list has three sources: the module registry, the modules that `PocketPy`
//! brings, and the modules that appear when those are imported.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::process::Command;

const LIST: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../kipferl-cli/src/generated_modules.rs"
);
const UPDATE: &str =
    "KIPFERL_UPDATE_MODULES=1 cargo test -p kipferl-runtime --test builtin_modules";

/// Importable, but not offered to programs. Names that start with an underscore
/// are private too.
const INTERNAL: &[&str] = &[
    // Constants of an integer type that the engine no longer has.
    "long_v1", // The engine's own terminal module. Programs use `term` and `tui`.
    "picoterm",
    // The native half of `os`. CPython's documentation says to import `os`.
    "posix",
];

/// A module name and the runtime feature that it needs.
type Modules = BTreeMap<String, Option<String>>;

#[test]
fn the_cli_knows_exactly_the_modules_of_this_runtime() {
    let registry = include_str!("../src/modules/mod.rs");
    let engine = include_str!("../../../pocketpy/vendor/pocketpy.c");
    let (registered, is_full) = registered(&gates(registry));
    let candidates: BTreeSet<_> = registered
        .keys()
        .cloned()
        .chain(names_in(
            engine,
            "static py_GlobalRef pk_load_c_builtin_module(",
        ))
        .chain(names_in(
            engine,
            "const char* load_kPythonLib(const char* name) {",
        ))
        .collect();
    let present = importable(&candidates);

    for name in registered.keys() {
        assert!(present.contains(name), "{name} is registered but fails");
    }
    for name in INTERNAL {
        assert!(present.contains(*name), "{name} no longer needs an entry");
    }

    let public: BTreeSet<_> = present.into_iter().filter(|name| is_public(name)).collect();
    let mut modules: Modules = public
        .iter()
        .map(|name| (name.clone(), feature(name, &registered)))
        .collect();
    // The compiler handles it. There is no module object.
    run("from __future__ import annotations\n");
    modules.insert("__future__".to_owned(), None);

    let namespaces: BTreeSet<_> = registered
        .keys()
        .flat_map(|name| {
            name.match_indices('.')
                .filter_map(|(dot, _)| name.get(..dot))
        })
        .filter(|parent| !registered.contains_key(*parent))
        .map(str::to_owned)
        .collect();

    let committed = fs::read_to_string(LIST)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    if is_full {
        let generated = render(&modules, &namespaces);
        if std::env::var_os("KIPFERL_UPDATE_MODULES").is_some() {
            fs::write(LIST, &generated).expect("write the list");
        } else {
            let lines = |text: &str| text.lines().map(str::to_owned).collect::<BTreeSet<_>>();
            let (listed, found) = (lines(&committed), lines(&generated));
            assert!(
                committed == generated,
                "the CLI's list of modules does not match the runtime\nonly in the list: {:?}\nonly in the runtime: {:?}\nRun: {UPDATE}",
                listed.difference(&found).collect::<Vec<_>>(),
                found.difference(&listed).collect::<Vec<_>>(),
            );
        }
        return;
    }

    // The core runtime has every module that needs no feature, and no other.
    let listed = parse(&committed);
    for (name, feature) in &listed {
        assert!(
            feature.is_some() || modules.contains_key(name),
            "{name} is listed as part of the core runtime. Run: {UPDATE}"
        );
    }
    for name in modules.keys() {
        let listed = listed.get(name);
        assert!(listed.is_some(), "{name} is not listed. Run: {UPDATE}");
        // The engine's own version of a module may stand in for the full one.
        assert!(
            listed == Some(&None) || !registered.contains_key(name),
            "{name} is in the core runtime, but the list asks for the full one. Run: {UPDATE}"
        );
    }
}

/// The feature that each entry of the registry needs, in order.
#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn gates(source: &str) -> Vec<Option<String>> {
    let body = source
        .split_once("const MODULES: &[NativeModule] = &[")
        .and_then(|(_, rest)| rest.split_once("\n];"))
        .map(|(body, _)| body)
        .expect("the registry");
    let mut gates = Vec::new();
    let mut gate = None;
    for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(rest) = line.strip_prefix("#[cfg(feature = \"") {
            let (feature, _) = rest.split_once("\")]").expect("one feature per entry");
            gate = Some(feature.to_owned());
        } else if line.ends_with(',') && !line.starts_with("//") {
            gates.push(gate.take());
        } else {
            assert!(line.starts_with("//"), "cannot read the entry {line:?}");
        }
    }
    gates
}

/// The registry with the feature of each entry, and whether nothing is left out.
#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn registered(gates: &[Option<String>]) -> (Modules, bool) {
    let names = kipferl_runtime::registered_modules();
    let is_full = names.len() == gates.len();
    let gates: Vec<_> = gates
        .iter()
        .filter(|gate| is_full || gate.is_none())
        .cloned()
        .collect();
    assert_eq!(
        names.len(),
        gates.len(),
        "this test needs all features or none"
    );
    let modules = names
        .iter()
        .map(|name| name.to_str().expect("module name").to_owned())
        .zip(gates)
        .collect();
    (modules, is_full)
}

/// The names that a function of the engine compares its argument with.
#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn names_in(source: &str, function: &str) -> Vec<String> {
    let (_, rest) = source.split_once(function).expect("the engine's function");
    let (body, _) = rest.split_once("\n}").expect("the end of the function");
    let names: Vec<_> = body
        .split("strcmp(name, \"")
        .skip(1)
        .filter_map(|rest| rest.split_once('"'))
        .map(|(name, _)| name.to_owned())
        .collect();
    assert!(!names.is_empty(), "no names in {function}");
    names
}

/// The candidates that this runtime can import, and the modules they bring along.
#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn importable(candidates: &BTreeSet<String>) -> BTreeSet<String> {
    let mut source = "import sys\n".to_owned();
    for name in candidates {
        write!(
            source,
            "try:\n    import {name}\nexcept ImportError:\n    pass\n"
        )
        .expect("write to a string");
    }
    source.push_str("for name in list(sys.modules):\n    print('module', name)\n");
    run(&source)
        .lines()
        .filter_map(|line| line.strip_prefix("module "))
        .map(str::to_owned)
        .collect()
}

#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn run(source: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("start the runtime");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 output")
}

fn is_public(name: &str) -> bool {
    !INTERNAL.contains(&name) && !name.split('.').any(|part| part.starts_with('_'))
}

/// A package needs what all of its modules need, and a child what its parent needs.
fn feature(name: &str, registered: &Modules) -> Option<String> {
    let mut parent = Some(name);
    while let Some(current) = parent {
        if let Some(feature) = registered.get(current) {
            return feature.clone();
        }
        parent = current.rsplit_once('.').map(|(parent, _)| parent);
    }
    let children: BTreeSet<_> = registered
        .iter()
        .filter(|(child, _)| {
            child
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('.'))
        })
        .map(|(_, feature)| feature)
        .collect();
    match children.into_iter().collect::<Vec<_>>().as_slice() {
        [feature] => (*feature).clone(),
        _ => None,
    }
}

#[expect(
    clippy::expect_used,
    reason = "A source or a runtime that this test cannot read must fail it immediately"
)]
fn render(modules: &Modules, namespaces: &BTreeSet<String>) -> String {
    let mut text = format!(
        "// @generated from the runtime's module registry; DO NOT EDIT.\n// {UPDATE}\n\n/// Every module that a program can import, and the runtime feature it needs.\n/// Modules without one are part of the core runtime.\n#[rustfmt::skip]\npub const MODULES: &[(&str, Option<&str>)] = &[\n"
    );
    for (name, feature) in modules {
        writeln!(text, "    ({name:?}, {feature:?}),").expect("write to a string");
    }
    text.push_str("];\n\n/// Packages that contain nothing but modules.\n#[rustfmt::skip]\npub const NAMESPACES: &[&str] = &[\n");
    for name in namespaces {
        writeln!(text, "    {name:?},").expect("write to a string");
    }
    text.push_str("];\n");
    text
}

fn parse(list: &str) -> Modules {
    list.lines()
        .filter_map(|line| line.trim().strip_prefix("(\"")?.strip_suffix("),"))
        .filter_map(|entry| entry.split_once("\", "))
        .map(|(name, feature)| {
            let feature = feature
                .strip_prefix("Some(\"")
                .and_then(|rest| rest.strip_suffix("\")"));
            (name.to_owned(), feature.map(str::to_owned))
        })
        .collect()
}
