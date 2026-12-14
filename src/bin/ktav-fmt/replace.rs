use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

pub(super) fn save(path: &Path, formatted: &str) -> io::Result<()> {
    replace(
        path,
        |file| file.write_all(formatted.as_bytes()),
        |a, b| fs::rename(a, b),
    )
}

fn replace(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
    commit: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "expected a writable regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() != 1 || meta.mode() & 0o6000 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "cannot replace a hard-linked or set-ID file",
            ));
        }
    }
    // Право записи в каталог не заменяет права записи в сам файл.
    OpenOptions::new().write(true).open(path)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    for attempt in 0..64 {
        let tmp = path.with_file_name(format!(".ktav-fmt-{}-{attempt}.tmp", std::process::id()));
        let mut file = match options.open(&tmp) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = (|| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let new = file.metadata()?;
                if (new.uid(), new.gid()) != (meta.uid(), meta.gid()) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "cannot preserve owner and group",
                    ));
                }
            }
            write(&mut file)?;
            file.set_permissions(meta.permissions())?;
            file.sync_all()?;
            drop(file);
            commit(&tmp, path)
        })();
        if let Err(error) = result {
            if let Err(cleanup) = fs::remove_file(&tmp) {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{error}; temporary file cleanup: {cleanup}"),
                ));
            }
            return Err(error);
        }
        return Ok(());
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot reserve a temporary file",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_leave_original_and_unrelated_files_intact() {
        let dir = std::env::temp_dir().join(format!("ktav-save-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("input");
        let other = dir.join(format!(".ktav-fmt-{}-0.tmp", std::process::id()));
        fs::write(&other, "other").unwrap();
        fs::write(&path, "original").unwrap();
        for partial in [true, false] {
            let err = replace(
                &path,
                |file| {
                    file.write_all(b"part")?;
                    if partial {
                        return Err(io::ErrorKind::WriteZero.into());
                    }
                    file.write_all(b" two")
                },
                |tmp, dest| {
                    assert_eq!(fs::read(tmp).unwrap(), b"part two");
                    assert_eq!(dest, path);
                    Err(io::ErrorKind::PermissionDenied.into())
                },
            )
            .unwrap_err();
            assert_eq!(
                err.kind(),
                if partial {
                    io::ErrorKind::WriteZero
                } else {
                    io::ErrorKind::PermissionDenied
                }
            );
            assert_eq!(fs::read(&path).unwrap(), b"original");
            assert_eq!(fs::read(&other).unwrap(), b"other");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        }
        fs::remove_file(other).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
