//! `kipferl release` from the source file to an installed program.
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[path = "support/macho.rs"]
mod macho;

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

#[expect(
    clippy::unwrap_used,
    reason = "Failure to create this isolated fixture or execute its child process must fail the test immediately"
)]
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "kipferl-release-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let fixture = Self(root.canonicalize().unwrap());
        // No test may reach the real `gh`, whatever goes wrong.
        fixture.tool("gh", "echo \"$*\" >> \"$HOME/gh.log\"\nexit 99");
        fixture
    }

    /// Put a shell script in front of the programs of this machine.
    fn tool(&self, name: &str, body: &str) {
        let name = format!("tools/{name}");
        self.write(&name, format!("#!/bin/sh\n{body}\n"));
        fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Everything that `gh` was asked to do.
    fn gh_calls(&self) -> String {
        fs::read_to_string(self.0.join("gh.log")).unwrap_or_default()
    }

    fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>, arguments: &[&str]) -> Command {
        let mut command = Command::new(program);
        let path = std::env::var("PATH").unwrap_or_default();
        command
            .args(arguments)
            .current_dir(&self.0)
            .env("PATH", format!("{}:{path}", self.0.join("tools").display()))
            .env("HOME", &self.0)
            .env("KIPFERL_CACHE_DIR", self.0.join("cache"))
            // Files in it come first; without them the CLI uses its own runtimes.
            .env("KIPFERL_RUNTIME_DIR", self.0.join("runtimes"));
        command
    }

    /// Releases for macOS must not depend on the age of the tracked runtimes.
    fn provide_macos_runtimes(&self) {
        for (target, cpu, room) in [
            ("macos-aarch64", macho::ARM64, macho::Room::Section),
            ("macos-x86_64", macho::X86_64, macho::Room::Padding(256)),
        ] {
            for name in ["pocketpy-kipferl", "pocketpy-kipferl-core"] {
                self.write(
                    &format!("runtimes/{name}-{target}"),
                    macho::runtime(cpu, room, name.as_bytes()),
                );
            }
        }
    }

    /// Run Kipferl and insist that it leaves `gh` alone.
    #[track_caller]
    fn kipferl(&self, arguments: &[&str]) -> Output {
        let output = self.kipferl_with_gh(arguments);
        assert_eq!(self.gh_calls(), "", "gh was called by {arguments:?}");
        output
    }

    fn kipferl_with_gh(&self, arguments: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_kipferl"), arguments)
            .output()
            .unwrap()
    }

    /// Point the finished install script at a server of this test.
    fn serve_installer_from(&self, server: &Server) {
        let name = "dist/release/1.2.0/install.sh";
        let script = self.read(name);
        assert!(script.contains(ADDRESS), "{script}");
        self.write(name, script.replace(ADDRESS, &server.url));
    }

    fn installer(&self, script: &str, arguments: &[&str]) -> Output {
        let mut all = vec![script];
        all.extend(arguments);
        self.command("sh", &all).output().unwrap()
    }
}

/// Releases accept only https, which the server of these tests does not speak.
const ADDRESS: &str = "https://files.example/hello";

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Serves the files of one directory and records the requested paths.
struct Server {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

#[expect(
    clippy::unwrap_used,
    reason = "Failure to serve this local fixture must fail the test immediately"
)]
impl Server {
    fn new() -> (Self, Arc<Mutex<PathBuf>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let directory = Arc::new(Mutex::new(PathBuf::new()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (served, seen) = (Arc::clone(&directory), Arc::clone(&requests));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap() > 2 {
                    line.clear();
                }
                let path = request.split_whitespace().nth(1).unwrap().to_owned();
                let file = served.lock().unwrap().join(path.trim_start_matches('/'));
                seen.lock().unwrap().push(path);
                let (status, body) = fs::read(file)
                    .map_or_else(|_| ("404 Not Found", Vec::new()), |body| ("200 OK", body));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        (Self { url, requests }, directory)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[track_caller]
fn success(output: &Output) -> String {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        text(&output.stdout),
        text(&output.stderr)
    );
    text(&output.stdout)
}

#[track_caller]
fn failure(output: &Output) -> String {
    assert!(!output.status.success(), "{}", text(&output.stdout));
    text(&output.stderr)
}

const fn host() -> &'static str {
    if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") {
            "macos-aarch64"
        } else {
            "macos-x86_64"
        }
    } else if cfg!(target_arch = "aarch64") {
        "linux-aarch64"
    } else {
        "linux-x86_64"
    }
}

const PROJECT: &str = r#"{
  "entry": "hello.py",
  "output": "dist/hello",
  "version": "1.2.0",
  "description": "Says \"hello\" to #{people}",
  "license": "MIT",
  "repository": "ada/hello"
}"#;

fn project(fixture: &Fixture) {
    fixture.write("kipferl.json", PROJECT);
    fixture.write("LICENSE", "MIT licence text\n");
    fixture.write(
        "hello.py",
        "import sys\nprint('Hello from', sys.argv[1:])\n",
    );
}

/// Every file below a directory with its content, without the cache.
#[expect(
    clippy::unwrap_used,
    reason = "An unreadable fixture must fail the test immediately"
)]
fn files_below(directory: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            if entry.file_name() != "cache" {
                files.insert(path.clone(), Vec::new());
                files.extend(files_below(&path));
            }
        } else {
            let content = fs::read(&path).unwrap_or_default();
            files.insert(path, content);
        }
    }
    files
}

/// Every file of a release directory with its content.
#[expect(
    clippy::unwrap_used,
    reason = "An unreadable release directory must fail the test immediately"
)]
fn contents(directory: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(directory)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_release_installs_from_a_web_server_and_refuses_a_changed_archive() {
    let fixture = Fixture::new();
    project(&fixture);
    let (server, directory) = Server::new();
    let output = fixture.kipferl(&["release", "--target", host(), "--download-url", ADDRESS]);
    success(&output);
    fixture.serve_installer_from(&server);
    let release = fixture.0.join("dist/release/1.2.0");
    *directory.lock().unwrap() = release.clone();

    let script = "dist/release/1.2.0/install.sh";
    let installed = success(&fixture.installer(script, &["--dir", "my tools"]));
    assert!(
        installed.contains("Installed my tools/hello"),
        "{installed}"
    );
    assert!(installed.contains("not in your PATH"), "{installed}");
    let program = fixture.0.join("my tools/hello");
    let run = fixture.command(&program, &["you"]).output().unwrap();
    assert_eq!(success(&run), "Hello from ['you']\n");
    assert_eq!(
        *server.requests.lock().unwrap(),
        [format!("/hello-1.2.0-{}.tar.gz", host())]
    );

    // The default is the user's own bin directory.
    success(&fixture.installer(script, &[]));
    assert!(fixture.0.join(".local/bin/hello").is_file());

    // A changed archive must leave the installed program alone.
    let archive = release.join(format!("hello-1.2.0-{}.tar.gz", host()));
    let mut changed = fs::read(&archive).unwrap();
    changed.push(0);
    fs::write(&archive, changed).unwrap();
    fs::write(&program, "previous version").unwrap();
    let message = failure(&fixture.installer(script, &["--dir", "my tools"]));
    assert!(message.contains("checksum"), "{message}");
    assert_eq!(fixture.read("my tools/hello"), "previous version");
    assert_eq!(fs::read_dir(fixture.0.join("my tools")).unwrap().count(), 1);

    fs::remove_file(&archive).unwrap();
    let message = failure(&fixture.installer(script, &[]));
    assert!(message.contains("could not download"), "{message}");
}

#[test]
fn the_install_script_picks_the_platform_and_explains_what_is_missing() {
    let fixture = Fixture::new();
    project(&fixture);
    fixture.provide_macos_runtimes();
    let (server, directory) = Server::new();
    success(&fixture.kipferl(&[
        "release",
        "--target",
        "macos-aarch64",
        "--download-url",
        ADDRESS,
    ]));
    fixture.serve_installer_from(&server);
    *directory.lock().unwrap() = fixture.0.join("dist/release/1.2.0");
    let script = "dist/release/1.2.0/install.sh";
    let path = format!(
        "{}:{}",
        fixture.0.join("fake").display(),
        std::env::var("PATH").unwrap()
    );
    let install = |system: &str, machine: &str, translated: &str| {
        for (name, body) in [
            (
                "uname",
                format!("[ \"$1\" = -s ] && echo {system} || echo {machine}"),
            ),
            ("sysctl", format!("echo {translated}")),
        ] {
            fixture.write(&format!("fake/{name}"), format!("#!/bin/sh\n{body}\n"));
            fs::set_permissions(
                fixture.0.join("fake").join(name),
                fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        fixture
            .command("sh", &[script, "--dir", "bin"])
            .env("PATH", &path)
            .output()
            .unwrap()
    };
    let output = success(&install("Darwin", "arm64", "0"));
    assert!(output.contains("not notarised"), "{output}");
    // A shell under Rosetta reports x86_64.
    success(&install("Darwin", "x86_64", "1"));
    for (system, machine, expected) in [
        ("Darwin", "x86_64", "not available for macos-x86_64"),
        ("Linux", "aarch64", "not available for linux-aarch64"),
        ("Linux", "riscv64", "riscv64 is not supported"),
        ("FreeBSD", "amd64", "FreeBSD is not supported"),
    ] {
        let message = failure(&install(system, machine, "0"));
        assert!(message.contains(expected), "{message}");
    }
    let message = failure(&fixture.installer(script, &["--wrong"]));
    assert!(message.contains("--wrong"), "{message}");
}

#[test]
fn every_platform_is_packed_and_the_same_input_gives_the_same_files() {
    let first = Fixture::new();
    let second = Fixture::new();
    let releases = [&first, &second].map(|fixture| {
        project(fixture);
        fixture.provide_macos_runtimes();
        let output = success(&fixture.kipferl(&["release", "--yes"]));
        assert!(output.contains("not notarised"), "{output}");
        assert!(output.contains(
            "curl -fsSL https://github.com/ada/hello/releases/download/v1.2.0/install.sh | sh"
        ));
        contents(&fixture.0.join("dist/release/1.2.0"))
    });
    assert_eq!(
        releases[0].keys().collect::<Vec<_>>(),
        [
            ".kipferl-release",
            "RELEASE_NOTES.md",
            "SHA256SUMS",
            "hello-1.2.0-linux-aarch64.tar.gz",
            "hello-1.2.0-linux-x86_64.tar.gz",
            "hello-1.2.0-macos-aarch64.tar.gz",
            "hello-1.2.0-macos-x86_64.tar.gz",
            "hello.rb",
            "install.sh",
        ]
    );
    for (name, content) in &releases[0] {
        assert!(releases[1][name] == *content, "{name} differs");
    }

    let release = first.0.join("dist/release/1.2.0");
    let mut check = if cfg!(target_os = "macos") {
        first.command("shasum", &["-a", "256", "-c", "SHA256SUMS"])
    } else {
        first.command("sha256sum", &["-c", "SHA256SUMS"])
    };
    let checked = success(&check.current_dir(&release).output().unwrap());
    assert_eq!(checked.lines().count(), 6, "{checked}");
    let archive = format!("hello-1.2.0-{}.tar.gz", host());
    let mut list = first.command("tar", &["-tzf", &archive]);
    assert_eq!(
        success(&list.current_dir(&release).output().unwrap()),
        format!(
            "hello-1.2.0-{0}/\nhello-1.2.0-{0}/hello\nhello-1.2.0-{0}/LICENSE\n",
            host()
        )
    );

    let formula = first.read("dist/release/1.2.0/hello.rb");
    assert!(formula.starts_with("class Hello < Formula\n"), "{formula}");
    assert!(
        formula.contains(r#"desc "Says \"hello\" to \#{people}""#),
        "{formula}"
    );
    assert!(formula.contains("not notarised"), "{formula}");
    let sums = first.read("dist/release/1.2.0/SHA256SUMS");
    let installer = first.read("dist/release/1.2.0/install.sh");
    for line in sums.lines().filter(|line| line.ends_with(".tar.gz")) {
        let digest = line.split_whitespace().next().unwrap();
        assert!(formula.contains(digest) && installer.contains(digest));
    }
    assert!(
        first
            .read("dist/release/1.2.0/RELEASE_NOTES.md")
            .contains("not notarised")
    );
    let syntax = first
        .command("ruby", &["-c", "dist/release/1.2.0/hello.rb"])
        .output();
    if let Ok(output) = syntax {
        success(&output);
    }
}

#[test]
fn a_dry_run_shows_the_plan_and_changes_nothing() {
    let fixture = Fixture::new();
    fixture.write("tool.py", "print('x')\n");
    let before = files_below(&fixture.0);
    let output = success(&fixture.kipferl(&[
        "release",
        "tool.py",
        "--version",
        "2.0.0-rc.1",
        "--repository",
        "https://github.com/ada/tools",
        "--github",
        "--dry-run",
    ]));
    for expected in [
        "tool 2.0.0-rc.1",
        "tool-2.0.0-rc.1-macos-aarch64.tar.gz",
        "tool-2.0.0-rc.1-linux-x86_64.tar.gz",
        "install.sh",
        "tool.rb",
        "v2.0.0-rc.1",
        "Nothing was built",
    ] {
        assert!(output.contains(expected), "missing {expected}:\n{output}");
    }
    assert_eq!(files_below(&fixture.0), before);
}

#[test]
fn mistakes_are_explained_before_anything_is_built() {
    let fixture = Fixture::new();
    fixture.write("tool.py", "print('x')\n");
    for (arguments, expected) in [
        (&["release"][..], "kipferl.json"),
        (&["release", "tool.py"], "--version"),
        (&["release", "gone.py", "--version", "1.0"], "not found"),
        (
            &["release", "tool.py", "--version", "v1"],
            "without a leading 'v'",
        ),
        (&["release", "tool.py", "--version"], "requires a version"),
        (
            &["release", "tool.py", "--target", "windows"],
            "unknown target",
        ),
        (
            &[
                "release",
                "tool.py",
                "--version",
                "1.0",
                "--name",
                "My Tool",
            ],
            "--name",
        ),
        (
            &["release", "tool.py", "--version", "1.0", "--github"],
            "--repository",
        ),
        (&["release", "tool.py", "--wrong"], "unknown option"),
        (
            &[
                "release",
                "tool.py",
                "--version",
                "1.0",
                "--download-url",
                "http://files.example",
            ],
            "starts with https://",
        ),
    ] {
        let message = failure(&fixture.kipferl(arguments));
        assert!(message.contains(expected), "{arguments:?}: {message}");
    }
    assert!(!fixture.0.join("dist").exists());

    // A broken program must not leave a half-finished release behind.
    fixture.write("broken.py", "def broken(:\n");
    let output = fixture.kipferl(&["release", "broken.py", "--version", "1.0", "-t", host()]);
    assert!(failure(&output).contains("there is no release"));
    assert!(!fixture.0.join("dist").exists());

    // Without an address the archives are still useful.
    let output =
        success(&fixture.kipferl(&["release", "tool.py", "--version", "1.0", "-t", host()]));
    assert!(output.contains("no install script"), "{output}");
    assert!(!fixture.0.join("dist/release/1.0/install.sh").exists());
    assert!(fixture.0.join("dist/release/1.0/SHA256SUMS").is_file());
}

#[test]
fn missing_modules_are_named_once_for_all_platforms() {
    let fixture = Fixture::new();
    fixture.provide_macos_runtimes();
    fixture.write(
        "tool.py",
        "try:\n    import optional\nexcept ImportError: pass\ndef plot():\n    import matplotlib\n",
    );
    let arguments = ["release", "tool.py", "--version", "1.0"];
    let release = [
        &arguments[..],
        &["-t", "macos-aarch64", "-t", "macos-x86_64"],
    ]
    .concat();
    for arguments in [&release[..], &[&arguments[..], &["--dry-run"]].concat()] {
        let output = fixture.kipferl(arguments);
        let report = success(&output);
        assert_eq!(
            report.matches("optional (tool.py:2)").count(),
            1,
            "{report}"
        );
        let warning = text(&output.stderr);
        assert_eq!(
            warning.matches("matplotlib (tool.py:5)").count(),
            1,
            "{warning}"
        );
    }
}

#[test]
fn warnings_about_the_source_are_shown_once_for_all_platforms() {
    let fixture = Fixture::new();
    fixture.provide_macos_runtimes();
    fixture.write(
        "tool.py",
        "print('\\d')\nclass A:\n    def __del__(self): print(1)\n",
    );
    let arguments = ["release", "tool.py", "--version", "1.0"];
    let release = [
        &arguments[..],
        &["-t", "macos-aarch64", "-t", "macos-x86_64"],
    ]
    .concat();
    for arguments in [&[&arguments[..], &["--dry-run"]].concat(), &release] {
        let output = fixture.kipferl(arguments);
        success(&output);
        let warning = text(&output.stderr);
        assert_eq!(
            warning
                .matches(
                    "tool.py:1: SyntaxWarning: invalid escape sequence '\\d'\n  print('\\d')\n"
                )
                .count(),
            1,
            "{warning}"
        );
        assert_eq!(warning.matches("SyntaxWarning").count(), 1, "{warning}");
        assert_eq!(warning.matches("tool.py:3\n").count(), 1, "{warning}");
        assert_eq!(warning.matches("__del__").count(), 1, "{warning}");
    }
}

#[test]
fn an_option_is_never_taken_as_the_value_of_another_one() {
    let fixture = Fixture::new();
    fixture.write("tool.py", "print('x')\n");
    let before = files_below(&fixture.0);
    for option in [
        "--name",
        "--version",
        "--description",
        "--homepage",
        "--license",
        "--repository",
        "--download-url",
        "--output",
        "-o",
        "--asset",
        "--target",
        "-t",
        "--confirm",
    ] {
        // Without the check, the first one publishes: the dry run is gone.
        for rest in [&["--dry-run"][..], &["-y"], &[""], &[]] {
            let mut arguments = vec!["release", "tool.py", "--github", option];
            arguments.extend(rest);
            for (name, value) in [
                ("--version", "1.0"),
                ("--repository", "ada/tool"),
                ("--confirm", "v1.0"),
            ] {
                if name != option && !rest.is_empty() {
                    arguments.extend([name, value]);
                }
            }
            let message = failure(&fixture.kipferl(&arguments));
            assert!(
                message.contains(&format!("{option} requires ")),
                "{arguments:?}: {message}"
            );
        }
    }
    assert_eq!(files_below(&fixture.0), before);
}

#[test]
fn no_single_mistake_publishes() {
    let fixture = Fixture::new();
    project(&fixture);
    let before = files_below(&fixture.0);
    let complete = ["release", "-t", host(), "--github", "--confirm", "v1.2.0"];
    for (arguments, expected) in [
        // A forgotten --dry-run.
        (&["release", "--github"][..], "add --confirm v1.2.0"),
        // A misspelled or misplaced one, next to everything else.
        (&[&complete[..], &["--dryrun"]].concat(), "unknown option"),
        (&[&complete[..], &["-dry-run"]].concat(), "unknown option"),
        (&[&complete[..], &["—dry-run"]].concat(), "not found"),
        (&[&complete[..], &["dry-run"]].concat(), "not found"),
        (
            &[&complete[..], &["--dry-run"]].concat(),
            "only one of them",
        ),
        // Another release than the one the user has in mind.
        (
            &["release", "--github", "--confirm", "v1.3.0"],
            "this release is v1.2.0",
        ),
        (
            &["release", "--github", "--confirm", "1.2.0"],
            "this release is v1.2.0",
        ),
        (
            &[&complete[..], &["--version", "1.4.0"]].concat(),
            "this release is v1.4.0",
        ),
        (
            &[&complete[..], &["--confirm", "v1.2.0"]].concat(),
            "given twice",
        ),
        (&["release", "--confirm", "v1.2.0"], "--github"),
        (
            &["release", "--githb", "--confirm", "v1.2.0"],
            "unknown option",
        ),
    ] {
        let message = failure(&fixture.kipferl(arguments));
        assert!(message.contains(expected), "{arguments:?}: {message}");
    }
    assert_eq!(files_below(&fixture.0), before);
}

#[test]
fn a_release_never_replaces_what_it_is_made_from() {
    let fixture = Fixture::new();
    project(&fixture);
    fixture.write("install.sh", "my original installer\n");
    fixture.write("data/RELEASE_NOTES.md", "my notes\n");
    std::os::unix::fs::symlink(&fixture.0, fixture.0.join("link")).unwrap();
    let before = files_below(&fixture.0);
    let release = |rest: &[&str]| {
        let mut arguments = vec!["release", "-t", host()];
        arguments.extend(rest);
        fixture.kipferl(&arguments)
    };
    for (arguments, expected) in [
        (&["--asset", "install.sh", "-o", "."][..], "install.sh"),
        // The same file under another name.
        (&["--asset", "install.sh", "-o", "link"], "install.sh"),
        (&["--asset", "data", "-o", "data"], "inside data"),
        (&["--asset", "data", "-o", "data/new/one"], "inside data"),
        (
            &["--asset", "data/RELEASE_NOTES.md", "-o", "data"],
            "data/RELEASE_NOTES.md",
        ),
        (
            &["--asset", "install.sh", "-o", ".", "--dry-run"],
            "install.sh",
        ),
    ] {
        let message = failure(&release(arguments));
        assert!(
            message.contains(expected) && message.contains("--output"),
            "{arguments:?}: {message}"
        );
        assert_eq!(files_below(&fixture.0), before, "{arguments:?}");
    }

    // A file that is in the way is found before the build, too.
    fs::create_dir_all(fixture.0.join("other/hello.rb")).unwrap();
    assert!(failure(&release(&["-o", "other"])).contains("is a directory"));
    assert_eq!(fs::read_dir(fixture.0.join("other")).unwrap().count(), 1);
}

#[test]
fn a_release_never_replaces_a_file_it_did_not_create() {
    let fixture = Fixture::new();
    project(&fixture);
    let release = |rest: &[&str]| {
        let mut arguments = vec!["release", "-t", host(), "-o", "."];
        arguments.extend(rest);
        fixture.kipferl(&arguments)
    };
    let refused = |rest: &[&str], expected: &[&str]| {
        let before = files_below(&fixture.0);
        for dry_run in [&[][..], &["--dry-run"]] {
            let message = failure(&release(&[rest, dry_run].concat()));
            for expected in [expected, &["Rename or delete", "--output"]].concat() {
                assert!(message.contains(expected), "no {expected}: {message}");
            }
            assert_eq!(files_below(&fixture.0), before);
        }
    };

    // Written by hand, and in the way of the first release.
    fixture.write("RELEASE_NOTES.md", "my notes\n");
    std::os::unix::fs::symlink("nowhere", fixture.0.join("hello.rb")).unwrap();
    refused(
        &[],
        &[
            "./RELEASE_NOTES.md (not from a release)",
            "./hello.rb (not from a release)",
        ],
    );
    fs::rename(
        fixture.0.join("RELEASE_NOTES.md"),
        fixture.0.join("my-notes.md"),
    )
    .unwrap();
    fs::remove_file(fixture.0.join("hello.rb")).unwrap();

    // A repeat needs no option, also with new content or another version.
    success(&release(&[]));
    fixture.write("hello.py", "print('changed')\n");
    success(&release(&["--version", "1.3.0"]));
    // The list still knows the archive from before the other version.
    let archive = fixture.0.join(format!("hello-1.2.0-{}.tar.gz", host()));
    let first = fs::read(&archive).unwrap();
    success(&release(&[]));
    assert_ne!(fs::read(&archive).unwrap(), first);
    assert_eq!(fixture.read("my-notes.md"), "my notes\n");

    // Edited since then, so it is not ours any more.
    let notes = fixture.read("RELEASE_NOTES.md");
    fixture.write("RELEASE_NOTES.md", format!("{notes}Thanks to Ada!\n"));
    refused(
        &[],
        &["./RELEASE_NOTES.md (changed since the last release)"],
    );
    fixture.write("RELEASE_NOTES.md", notes);
    success(&release(&["--dry-run"]));

    // The list itself is a file like the others.
    let list = fixture.read(".kipferl-release");
    fixture.write(".kipferl-release", format!("{list}# mine\n"));
    refused(&[], &["./.kipferl-release (changed by hand"]);
    fs::remove_file(fixture.0.join(".kipferl-release")).unwrap();
    refused(&[], &["./install.sh (not from a release)"]);
}

#[test]
fn a_file_that_appears_during_the_build_is_kept() {
    let fixture = Fixture::new();
    project(&fixture);
    let output = fixture.0.join("out");
    fs::create_dir(&output).unwrap();
    // This stand-in runs after the first look at the directory.
    fixture.tool(
        "gh",
        "echo \"$*\" >> \"$HOME/gh.log\"\necho 'my notes' > \"$HOME/out/RELEASE_NOTES.md\"\necho 'release not found' >&2\nexit 1",
    );
    let message = failure(&fixture.kipferl_with_gh(&[
        "release",
        "-t",
        host(),
        "-o",
        "out",
        "--github",
        "--confirm",
        "v1.2.0",
    ]));
    assert!(
        message.contains("out/RELEASE_NOTES.md (not from a release)"),
        "{message}"
    );
    assert_eq!(fixture.read("out/RELEASE_NOTES.md"), "my notes\n");
    assert_eq!(contents(&output).len(), 1);
    assert_eq!(fixture.gh_calls().lines().count(), 1);
}

#[test]
fn a_failed_release_leaves_the_last_one_alone() {
    let fixture = Fixture::new();
    project(&fixture);
    let release = |rest: &[&str]| {
        let mut arguments = vec!["release", "-t", host()];
        arguments.extend(rest);
        fixture.kipferl(&arguments)
    };
    success(&release(&[]));
    let finished = files_below(&fixture.0.join("dist"));
    // The second platform fails, so the first one is already built.
    fixture.provide_macos_runtimes();
    fixture.write("runtimes/pocketpy-kipferl-macos-x86_64", "not a program");
    fixture.write(
        "runtimes/pocketpy-kipferl-core-macos-x86_64",
        "not a program",
    );
    fixture.write("hello.py", "print('changed')\n");
    let message = failure(&release(&["-t", "macos-aarch64", "-t", "macos-x86_64"]));
    assert!(message.contains("there is no release"), "{message}");
    assert_eq!(files_below(&fixture.0.join("dist")), finished);

    // A repeated release replaces its own files.
    success(&release(&[]));
    let again = files_below(&fixture.0.join("dist"));
    assert!(again.keys().eq(finished.keys()));
    assert_ne!(again, finished);
}

#[test]
fn github_uploads_only_when_asked_and_never_replaces_a_release() {
    let fixture = Fixture::new();
    project(&fixture);
    let target = ["release", "--target", host()];
    // `kipferl` fails the test when gh is called.
    success(&fixture.kipferl(&target));
    fs::remove_dir_all(fixture.0.join("dist")).unwrap();
    let preview = success(&fixture.kipferl(&["release", "--github", "--dry-run"]));
    assert!(
        preview.contains("--confirm v1.2.0") && preview.contains("on ada/hello"),
        "{preview}"
    );

    // Answers like the real one.
    let release = |view: &str| {
        fixture.tool(
            "gh",
            &format!(
                "echo \"$*\" >> \"$HOME/gh.log\"\nif [ \"$2\" = view ]; then\n{view}\nfi\necho https://github.com/ada/hello/releases/tag/v1.2.0"
            ),
        );
        let publish = ["--github", "--confirm", "v1.2.0"];
        fixture.kipferl_with_gh(&[&target[..], &publish].concat())
    };
    let message = failure(&release("exit 0"));
    assert!(
        message.contains("already has a release v1.2.0"),
        "{message}"
    );
    let message = failure(&release("echo 'HTTP 401' >&2; exit 1"));
    assert!(message.contains("HTTP 401"), "{message}");
    assert!(!fixture.gh_calls().contains("create"));
    assert!(!fixture.0.join("dist").exists());

    let output = success(&release("echo 'release not found' >&2; exit 1"));
    assert!(output.contains("/releases/tag/v1.2.0"), "{output}");
    let log = fixture.gh_calls();
    let create = log.lines().last().unwrap();
    assert_eq!(
        create,
        format!(
            "release create v1.2.0 hello-1.2.0-{}.tar.gz install.sh hello.rb SHA256SUMS --repo github.com/ada/hello --title hello 1.2.0 --notes-file RELEASE_NOTES.md --verify-tag",
            host()
        )
    );
}
