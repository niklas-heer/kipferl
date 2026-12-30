//! The folders that the raw runtime searches for modules.
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[expect(
    clippy::unwrap_used,
    reason = "Failure to create this isolated fixture must fail the test immediately"
)]
fn folder(name: &str, files: &[(&str, &str)]) -> Folder {
    let root = std::env::temp_dir().join(format!("kipferl-import-{name}-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let folder = Folder(root.canonicalize().unwrap());
    for (path, content) in files {
        let path = folder.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    folder
}

#[expect(
    clippy::unwrap_used,
    reason = "Failure to execute the runtime must fail the test immediately"
)]
fn run(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn a_link_leads_to_the_folder_of_the_script() {
    let folder = folder(
        "link",
        &[
            (
                "real/app.py",
                "import sys, beside\nprint(sys.path == [sys.argv[1]])\n",
            ),
            ("real/beside.py", "print('real')\n"),
            ("links/beside.py", "print('links')\n"),
            ("beside.py", "print('current')\n"),
        ],
    );
    symlink("../real/app.py", folder.0.join("links/app.py")).unwrap();
    let real = folder.0.join("real");
    let runtime = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"));
        command.current_dir(&folder.0);
        command
    };
    for script in ["links/app.py", "real/app.py", "links/../real/app.py"] {
        let output = run(runtime().arg(script).arg(&real));
        assert_eq!(output, "real\nTrue\n", "{script}");
    }
    let script = fs::File::open(real.join("app.py")).unwrap();
    let output = run(runtime().arg("/dev/stdin").arg(&real).stdin(script));
    assert_eq!(output, "real\nTrue\n", "a file as standard input");

    let source = "import sys, beside\nprint(sys.path)\n";
    assert_eq!(run(runtime().args(["-c", source])), "current\n['']\n");

    // A pipe has no folder. The current one must not take its place.
    let mut child = runtime()
        .arg("/dev/stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), source.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(
        message.ends_with("ModuleNotFoundError: No module named 'beside'\n"),
        "{message}"
    );
}

#[test]
fn only_regular_files_are_modules() {
    let folder = folder(
        "special",
        &[
            ("first/folder.py/inside.txt", ""),
            ("first/both.py/inside.txt", ""),
            ("first/closed.py", "print('closed')\n"),
            ("second/both.py", "print('second')\n"),
            ("second/empty.py", ""),
        ],
    );
    let pipe = folder.0.join("first/pipe.py");
    assert!(Command::new("mkfifo").arg(pipe).status().unwrap().success());
    symlink("missing.py", folder.0.join("first/broken.py")).unwrap();
    symlink("loop.py", folder.0.join("first/loop.py")).unwrap();
    fs::set_permissions(
        folder.0.join("first/closed.py"),
        fs::Permissions::from_mode(0o000),
    )
    .unwrap();
    // The file permissions do not stop root.
    let names = if fs::File::open(folder.0.join("first/closed.py")).is_ok() {
        "'folder', 'pipe', 'broken', 'loop'"
    } else {
        "'folder', 'pipe', 'broken', 'loop', 'closed'"
    };
    let source = format!(
        "
import sys
sys.path[:] = ['first', 'second']
for name in [{names}]:
    try:
        __import__(name)
    except ImportError as error:
        assert error.name == name
    else:
        print('imported', name)
import both, empty
print(empty.__file__ == sys.argv[1])
"
    );
    let output = run(Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", &source])
        .arg(folder.0.join("second/empty.py"))
        .current_dir(&folder.0));
    assert_eq!(output, "second\nTrue\n");
}
