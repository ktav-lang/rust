//! `ktav-fmt` — a comment-preserving formatter CLI for Ktav documents
//! (issue rust#13). Three flags only, hand-rolled: this repository keeps
//! a deliberately lean runtime dependency tree (`serde_json` is dev-only
//! and stays that way), and a CLI argument parser is the one place a
//! new dependency might have been defensible for a richer surface — it
//! isn't here, since there are only three flags to parse.
//!
//! ```text
//! ktav-fmt <file>...        format each file in place
//! ktav-fmt --stdout <file>  print the formatted result, don't touch the file
//! ktav-fmt --check <file>...   exit non-zero if any file isn't already
//!                               formatted; nothing is written
//! ktav-fmt -                 read one document from stdin, write to stdout
//! ```

#[path = "ktav-fmt/replace.rs"]
mod replace;

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

macro_rules! diagnostic {
    ($($args:tt)*) => {{
        let _ = writeln!(io::stderr().lock(), $($args)*);
    }};
}

enum Mode {
    InPlace,
    Stdout,
    Check,
}

fn main() -> ExitCode {
    let mut mode = Mode::InPlace;
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut saw_flag_conflict = false;

    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("--check") => {
                if matches!(mode, Mode::Stdout) {
                    saw_flag_conflict = true;
                }
                mode = Mode::Check;
            }
            Some("--stdout") => {
                if matches!(mode, Mode::Check) {
                    saw_flag_conflict = true;
                }
                mode = Mode::Stdout;
            }
            Some("-h" | "--help") => {
                print_usage();
                return ExitCode::SUCCESS;
            }
            Some(other) if other.starts_with('-') && other.len() > 1 => {
                diagnostic!("ktav-fmt: unrecognized flag '{other}'");
                print_usage();
                return ExitCode::FAILURE;
            }
            _ => paths.push(arg.into()),
        }
    }

    if saw_flag_conflict {
        diagnostic!("ktav-fmt: --check and --stdout are mutually exclusive");
        return ExitCode::FAILURE;
    }

    if paths.is_empty() {
        diagnostic!("ktav-fmt: no input files (pass a path, or '-' for stdin)");
        print_usage();
        return ExitCode::FAILURE;
    }

    let mut had_error = false;
    let mut found_unformatted = false;

    for path in &paths {
        let is_stdin = path.as_os_str() == "-";

        let (original, snapshot) = if is_stdin {
            let mut buf = String::new();
            match io::stdin().read_to_string(&mut buf) {
                Ok(_) => (buf, None),
                Err(e) => {
                    diagnostic!("ktav-fmt: reading stdin: {e}");
                    had_error = true;
                    continue;
                }
            }
        } else {
            match File::open(path).and_then(|mut file| {
                let meta = file.metadata()?;
                let mut text = String::new();
                file.read_to_string(&mut text)?;
                Ok((text, Some(meta)))
            }) {
                Ok(input) => input,
                Err(e) => {
                    diagnostic!("ktav-fmt: {}: {e}", path.display());
                    had_error = true;
                    continue;
                }
            }
        };

        let formatted = match ktav::format_str(&original) {
            Ok(s) => s,
            Err(e) => {
                diagnostic!("ktav-fmt: {}: {e}", path.display());
                had_error = true;
                continue;
            }
        };

        match mode {
            Mode::Check => {
                if formatted != original {
                    if let Err(e) = write_path(path) {
                        diagnostic!("ktav-fmt: writing stdout: {e}");
                        return ExitCode::FAILURE;
                    }
                    found_unformatted = true;
                }
            }
            Mode::Stdout => {
                if let Err(e) = io::stdout().write_all(formatted.as_bytes()) {
                    diagnostic!("ktav-fmt: writing stdout: {e}");
                    had_error = true;
                }
            }
            Mode::InPlace => {
                if let Some(meta) = snapshot {
                    if formatted != original {
                        if let Err(e) = replace::save(path, &meta, original.as_bytes(), &formatted)
                        {
                            diagnostic!("ktav-fmt: {}: {e}", path.display());
                            had_error = true;
                        }
                    }
                } else if let Err(e) = io::stdout().write_all(formatted.as_bytes()) {
                    diagnostic!("ktav-fmt: writing stdout: {e}");
                    had_error = true;
                }
            }
        }
    }

    if had_error || (matches!(mode, Mode::Check) && found_unformatted) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn write_path(path: &Path) -> io::Result<()> {
    let mut out = io::stdout().lock();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        out.write_all(path.as_os_str().as_bytes())?;
        out.write_all(b"\n")
    }
    #[cfg(not(unix))]
    writeln!(out, "{}", path.display())
}

fn print_usage() {
    diagnostic!("Usage: ktav-fmt [--check | --stdout] <file>...");
    diagnostic!("       ktav-fmt -                        (read stdin, write stdout)");
    diagnostic!();
    diagnostic!("  --check   exit non-zero if any input is not already formatted;");
    diagnostic!("            nothing is written — unformatted paths are printed");
    diagnostic!("  --stdout  print the formatted result instead of writing in place");
    diagnostic!("  In-place formatting replaces the named file; symlinks are refused.");
    diagnostic!(
        "  Unix: hard links are refused. Other systems: other names keep the old contents."
    );
    diagnostic!("  Use --stdout to manage ACLs or extended metadata yourself.");
    diagnostic!("  -h, --help  show this message");
}
