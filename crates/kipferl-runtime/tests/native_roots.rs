use std::path::PathBuf;
use std::process::{Command, Output};

/// Native code keeps the values it still needs when Python code runs in the
/// middle of a call and collects garbage. A mistake here reads freed memory,
/// so the sanitized suites run this script too.
#[test]
#[expect(
    clippy::expect_used,
    reason = "The test fails immediately when its folder or process cannot be set up."
)]
fn native_calls_keep_their_values_while_python_code_collects_garbage() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/native_roots.py");
    let folder = std::env::temp_dir().join(format!("kipferl-native-roots-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("create a working folder");
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .arg(&script)
        .current_dir(&folder)
        .output();
    std::fs::remove_dir_all(&folder).expect("remove the working folder");
    let output = output.expect("run the Kipferl runtime");
    assert!(output.status.success(), "{}", diagnostic(&output));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        include_str!("fixtures/native_roots.expected"),
        "{}",
        diagnostic(&output)
    );
}

fn diagnostic(output: &Output) -> String {
    format!(
        "status: {}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}
