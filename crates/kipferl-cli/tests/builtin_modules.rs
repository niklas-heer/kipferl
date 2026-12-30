//! Every module that `kipferl build` accepts has to work in the built app, with
//! the runtime that the build selects.
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[path = "../src/generated_modules.rs"]
mod generated;

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_app_with_every_core_module_runs_on_the_core_runtime() {
    // `importlib` can load any module by name, so it selects the full runtime.
    builds_and_runs("core", |name, feature| {
        feature.is_none() && name != "importlib"
    });
}

#[test]
fn an_app_with_every_module_runs_on_the_full_runtime() {
    builds_and_runs("full", |_, _| true);
}

#[expect(
    clippy::expect_used,
    reason = "Failure to create the fixture or start a program must fail the test immediately"
)]
fn builds_and_runs(profile: &str, wanted: impl Fn(&str, Option<&str>) -> bool) {
    let directory = Directory(std::env::temp_dir().join(format!(
        "kipferl-builtin-modules-{profile}-{}",
        std::process::id()
    )));
    fs::create_dir(&directory.0).expect("create the directory");
    let mut source = "from __future__ import annotations\n".to_owned();
    for (name, feature) in generated::MODULES {
        if *name != "__future__" && wanted(name, *feature) {
            writeln!(source, "import {name}").expect("write to a string");
        }
    }
    for package in generated::NAMESPACES {
        for (name, feature) in generated::MODULES {
            if let Some((parent, child)) = name.rsplit_once('.')
                && parent == *package
                && wanted(name, *feature)
            {
                writeln!(source, "from {parent} import {child}").expect("write to a string");
            }
        }
    }
    source.push_str("print('all imported')\n");
    fs::write(directory.0.join("app.py"), &source).expect("write the app");

    let built = run(
        Path::new(env!("CARGO_BIN_EXE_kipferl")),
        &["build", "app.py", "-o", "app"],
        &directory.0,
    );
    let summary = String::from_utf8_lossy(&built.stdout).into_owned();
    assert!(
        summary.contains(&format!("Runtime profile {profile}")),
        "{summary}"
    );
    let ran = run(&directory.0.join("app"), &[], &directory.0);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "all imported\n");
}

#[expect(
    clippy::expect_used,
    reason = "Failure to create the fixture or start a program must fail the test immediately"
)]
fn run(program: &Path, arguments: &[&str], directory: &Path) -> Output {
    let output = Command::new(program)
        .args(arguments)
        .current_dir(directory)
        .env("KIPFERL_CACHE_DIR", directory.join("cache"))
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .env_remove("FORCE_COLOR")
        .output()
        .expect("start the program");
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}
