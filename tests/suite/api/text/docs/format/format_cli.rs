//! CLI surface tests for the `ktav-fmt` binary (issue rust#13): format
//! in place, format to stdout, and `--check` exiting non-zero on
//! unformatted input with nothing written.
//!
//! The binary is behind the `cli` feature (see Cargo.toml), so this file
//! compiles to nothing without it — `CARGO_BIN_EXE_ktav-fmt` only exists
//! when the bin target is built. CI runs the suite with
//! `--all-features`, so these tests do run on every push; a plain
//! `cargo test` skips them silently, which is the one thing to remember
//! when running the suite by hand.
#![cfg(feature = "cli")]

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_ktav-fmt")
}

fn write_temp(name: &str, contents: &str) -> std::path::PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "ktav_fmt_cli_test_{}_{}_{name}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(&path, contents).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn replacement_preserves_mode_and_refuses_links() {
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
    let src = "a: {b: 1}\n";
    let path = write_temp("mode.ktav", src);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let link = path.with_extension("link");
    symlink(&path, &link).unwrap();
    let run = |p: &std::path::Path| Command::new(bin()).arg(p).output().unwrap().status.code();
    assert_eq!(run(&link), Some(1));
    assert!(link.is_symlink());
    fs::remove_file(&link).unwrap();
    fs::hard_link(&path, &link).unwrap();
    assert_eq!(run(&path), Some(1));
    assert_eq!(fs::read_to_string(&link).unwrap(), src);
    assert_eq!(fs::metadata(&path).unwrap().nlink(), 2);
    fs::remove_file(link).unwrap();
    assert_eq!(run(&path), Some(0));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: {\n    b: 1\n}\n");
    let meta = fs::metadata(&path).unwrap();
    assert_eq!(meta.mode() & 0o777, 0o640);
    assert_eq!(run(&path), Some(0));
    assert_eq!(fs::metadata(&path).unwrap().ino(), meta.ino());
    fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn windows_replaces_only_the_requested_hard_link() {
    let original = "a: {b: 1}\n";
    let path = write_temp("hardlink.ktav", original);
    let other = path.with_extension("alias");
    fs::hard_link(&path, &other).unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(&other).unwrap(), original);
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: {\n    b: 1\n}\n");
    fs::remove_file(other).unwrap();
    fs::remove_file(path).unwrap();
}

#[cfg(unix)]
#[test]
fn set_id_input_is_not_replaced() {
    use std::os::unix::fs::PermissionsExt;
    let original = "a: {b: 1}\n";
    let path = write_temp("setid.ktav", original);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o4600)).unwrap();
    let out = Command::new(bin()).arg(&path).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    fs::remove_file(path).unwrap();
}

#[test]
fn formats_in_place() {
    let path = write_temp(
        "in_place.ktav",
        "## note\ndb: {host: primary, port: 5432}\n",
    );
    let status = Command::new(bin()).arg(&path).status().unwrap();
    assert!(status.success());
    let out = fs::read_to_string(&path).unwrap();
    assert_eq!(
        out,
        "## note\ndb: {\n    host: primary\n    port: 5432\n}\n"
    );
    fs::remove_file(&path).ok();
}

#[test]
fn stdout_mode_does_not_touch_the_file() {
    let original = "db: {host: primary, port: 5432}\n";
    let path = write_temp("stdout_mode.ktav", original);
    let output = Command::new(bin())
        .arg("--stdout")
        .arg(&path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed, "db: {\n    host: primary\n    port: 5432\n}\n");
    // File on disk is untouched.
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    fs::remove_file(&path).ok();
}

#[test]
fn check_exits_zero_on_already_formatted_input_and_writes_nothing() {
    let already_formatted = "db: {\n    host: primary\n    port: 5432\n}\n";
    let path = write_temp("check_ok.ktav", already_formatted);
    let output = Command::new(bin())
        .arg("--check")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stdout.is_empty(),
        "expected no stdout for an already-formatted file"
    );
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        already_formatted,
        "file must be untouched"
    );
    fs::remove_file(&path).ok();
}

#[test]
fn check_exits_nonzero_on_unformatted_input_and_writes_nothing() {
    let unformatted = "db: {host: primary, port: 5432}\n";
    let path = write_temp("check_fail.ktav", unformatted);
    let output = Command::new(bin())
        .arg("--check")
        .arg(&path)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        unformatted,
        "file must be untouched by --check"
    );
    fs::remove_file(&path).ok();
}

#[test]
fn invalid_utf8_stdin_is_not_formatted_and_batch_continues() {
    let path = write_temp("after-stdin", "a: {b: 1}\n");
    let mut child = Command::new(bin())
        .arg("-")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"a: \xff\n").unwrap();
    let result = child.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8(result.stderr)
        .unwrap()
        .contains("reading stdin"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: {\n    b: 1\n}\n");
    fs::remove_file(path).unwrap();
}

#[test]
fn reads_stdin_and_writes_stdout() {
    let mut child = Command::new(bin())
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"db: {host: primary, port: 5432}\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "db: {\n    host: primary\n    port: 5432\n}\n"
    );
}

#[test]
fn errors_on_missing_file_without_panicking() {
    let output = Command::new(bin())
        .arg("/no/such/file.ktav")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!output.stderr.is_empty());
}

#[test]
fn no_arguments_prints_usage_and_fails() {
    let output = Command::new(bin()).output().unwrap();
    assert!(!output.status.success());
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct CliCases {
    help: [String; 2],
    errors: [(Vec<String>, String); 3],
    malformed: String,
    invalid_utf8: Vec<u8>,
    valid: String,
    formatted: String,
}

#[test]
fn flags_and_conflicts_have_stable_exit_codes() {
    let Some(cases) = crate::regressions::load::<CliCases>("cli") else {
        return;
    };
    for flag in cases.help {
        let out = Command::new(bin()).arg(flag).output().unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8(out.stderr).unwrap().contains("Usage:"));
    }
    for (args, diagnostic) in cases.errors {
        let out = Command::new(bin()).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8(out.stderr).unwrap().contains(&diagnostic));
    }
}

#[test]
fn batch_preserves_invalid_inputs_and_continues() {
    let Some(cases) = crate::regressions::load::<CliCases>("cli") else {
        return;
    };
    let malformed = write_temp("malformed", &cases.malformed);
    let bytes = write_temp("bytes", "");
    fs::write(&bytes, &cases.invalid_utf8).unwrap();
    let valid = write_temp("valid", &cases.valid);
    let out = Command::new(bin())
        .args([&malformed, &bytes, &valid])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(fs::read(&bytes).unwrap(), cases.invalid_utf8);
    assert_eq!(fs::read_to_string(&malformed).unwrap(), cases.malformed);
    assert_eq!(fs::read_to_string(&valid).unwrap(), cases.formatted);
    for path in [malformed, bytes, valid] {
        fs::remove_file(path).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn read_only_file_reports_write_failure() {
    let src = "a: {b: 1}\n";
    let path = write_temp("readonly", src);
    let original = fs::metadata(&path).unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();
    let result = Command::new(bin()).arg(&path).output();
    fs::set_permissions(&path, original).unwrap();
    let out = result.unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stderr).unwrap().contains("readonly"));
    assert_eq!(fs::read_to_string(&path).unwrap(), src);
    fs::remove_file(path).unwrap();
}

#[cfg(unix)]
#[test]
fn non_utf8_path_is_reported_byte_for_byte() {
    use std::os::unix::ffi::OsStrExt;
    let mut path = write_temp("native", "");
    fs::remove_file(&path).unwrap();
    path.set_extension(std::ffi::OsStr::from_bytes(b"\xff"));
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        // APFS может отклонить само имя файла (EILSEQ).
        #[cfg(target_os = "macos")]
        Err(err) if err.raw_os_error() == Some(92) => {
            let out = Command::new(bin())
                .arg("--check")
                .arg(&path)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1));
            assert!(out.stdout.is_empty());
            let stderr = String::from_utf8(out.stderr).unwrap();
            assert!(
                stderr.contains(&format!("ktav-fmt: {}:", path.display())),
                "{stderr}"
            );
            return;
        }
        Err(err) => panic!("{}: {err}", path.display()),
    };
    file.write_all(b"a: {b: 1}\n").unwrap();
    drop(file);
    let out = Command::new(bin())
        .arg("--check")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, [path.as_os_str().as_bytes(), b"\n"].concat());
    assert!(Command::new(bin()).arg(&path).status().unwrap().success());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a: {\n    b: 1\n}\n");
    fs::remove_file(path).unwrap();
}

#[test]
fn unwritable_diagnostics_do_not_change_exit_codes() {
    let path = write_temp("stderr", "a: 1\na: 2\n");
    let missing = path.with_extension("missing");
    for (arg, code) in [
        (std::ffi::OsStr::new("--help"), 0),
        (std::ffi::OsStr::new("--unknown"), 1),
        (path.as_os_str(), 1),
        (missing.as_os_str(), 1),
    ] {
        let status = Command::new(bin())
            .arg(arg)
            .stderr(fs::File::open(&path).unwrap())
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(code));
    }
    let mut child = Command::new(bin())
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    drop(child.stderr.take());
    child.stdin.take().unwrap().write_all(b"a: 1\n").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
    fs::remove_file(path).unwrap();
}

#[test]
fn closed_pipe_is_an_io_error_not_a_panic() {
    for args in [&["--check", "-"][..], &["--stdout", "-"], &["-"]] {
        let mut child = Command::new(bin())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        drop(child.stdout.take());
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"a: {b: 1}\n")
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8(out.stderr)
            .unwrap()
            .contains("writing stdout"));
    }
}
