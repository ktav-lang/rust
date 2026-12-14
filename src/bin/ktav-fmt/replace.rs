use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) fn save(
    path: &Path,
    meta: &Metadata,
    original: &str,
    formatted: &str,
) -> io::Result<()> {
    replace(
        path,
        meta,
        original.as_bytes(),
        |file| file.write_all(formatted.as_bytes()),
        finish,
        |a, b| fs::rename(a, b),
    )
}

fn conflict() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "input changed during formatting; refusing to overwrite",
    )
}

fn check_metadata(before: &Metadata, now: &Metadata) -> io::Result<()> {
    if !now.is_file()
        || before.len() != now.len()
        || before.permissions() != now.permissions()
        || before.modified()? != now.modified()?
    {
        return Err(conflict());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (
            before.dev(),
            before.ino(),
            before.uid(),
            before.gid(),
            before.nlink(),
        ) != (now.dev(), now.ino(), now.uid(), now.gid(), now.nlink())
        {
            return Err(conflict());
        }
    }
    #[cfg(windows)]
    if before.created()? != now.created()? {
        return Err(conflict());
    }
    Ok(())
}

// Проверка перед rename сокращает окно гонки, но не заменяет блокировку.
fn check_source(path: &Path, before: &Metadata, original: &[u8]) -> io::Result<()> {
    check_metadata(before, &fs::symlink_metadata(path)?)?;
    let mut source = File::open(path)?;
    check_metadata(before, &source.metadata()?)?;
    let mut buf = [0; 8192];
    for chunk in original.chunks(buf.len()) {
        source.read_exact(&mut buf[..chunk.len()])?;
        if &buf[..chunk.len()] != chunk {
            return Err(conflict());
        }
    }
    if source.read(&mut buf[..1])? != 0 {
        return Err(conflict());
    }
    check_metadata(before, &fs::symlink_metadata(path)?)
}

fn finish(file: &File, meta: &Metadata) -> io::Result<()> {
    file.set_permissions(meta.permissions())?;
    file.sync_all()
}

fn replace(
    path: &Path,
    meta: &Metadata,
    original: &[u8],
    write: impl FnOnce(&mut File) -> io::Result<()>,
    finalize: impl FnOnce(&File, &Metadata) -> io::Result<()>,
    commit: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    check_metadata(meta, &fs::symlink_metadata(path)?)?;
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
            finalize(&file, meta)?;
            drop(file);
            check_source(path, meta, original)?;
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

    #[cfg(unix)]
    #[test]
    fn permission_and_link_changes_abort_without_touching_bytes() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("ktav-mode-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("input");
        let alias = dir.join("other");
        fs::write(&path, "original").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let before = fs::metadata(&path).unwrap();
        fs::hard_link(&path, &alias).unwrap();
        assert_eq!(
            save(&path, &before, "original", "new").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_file(alias).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(
            save(&path, &before, "original", "new").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let readonly = fs::metadata(&path).unwrap();
        assert_eq!(
            save(&path, &readonly, "original", "new")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn concurrent_changes_abort_commit_and_clean_up() {
        let dir = std::env::temp_dir().join(format!("ktav-conflict-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("input");
        for action in ["same length", "longer", "remove", "replace"] {
            fs::write(&path, "original").unwrap();
            let before = fs::metadata(&path).unwrap();
            let err = replace(
                &path,
                &before,
                b"original",
                |file| {
                    file.write_all(b"formatted")?;
                    match action {
                        "remove" => fs::remove_file(&path),
                        "replace" => {
                            let next = dir.join("next");
                            fs::write(&next, "modified")?;
                            fs::rename(next, &path)
                        }
                        "longer" => fs::write(&path, "user changes"),
                        _ => fs::write(&path, "modified"),
                    }
                },
                finish,
                |_, _| panic!("unexpected commit: {action}"),
            )
            .unwrap_err();
            if action == "remove" {
                assert_eq!(err.kind(), io::ErrorKind::NotFound);
                assert!(!path.exists());
            } else {
                assert_eq!(err.kind(), io::ErrorKind::InvalidData);
                let expected = if action == "longer" {
                    "user changes"
                } else {
                    "modified"
                };
                assert_eq!(fs::read_to_string(&path).unwrap(), expected);
                fs::remove_file(&path).unwrap();
            }
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        }
        let mut original = vec![b'a'; 8193];
        fs::write(&path, &original).unwrap();
        let meta = fs::metadata(&path).unwrap();
        original[8192] = b'b';
        assert_eq!(
            check_source(&path, &meta, &original).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert!(check_source(&path, &meta, &original[..8192]).is_err());
        for attempt in 0..64 {
            let other = dir.join(format!(".ktav-fmt-{}-{attempt}.tmp", std::process::id()));
            fs::write(other, "other").unwrap();
        }
        assert_eq!(
            save(&path, &meta, &"a".repeat(8193), "new")
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), vec![b'a'; 8193]);
        for attempt in 0..64 {
            let other = dir.join(format!(".ktav-fmt-{}-{attempt}.tmp", std::process::id()));
            assert_eq!(fs::read(&other).unwrap(), b"other");
            fs::remove_file(other).unwrap();
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn finalization_and_cleanup_failures_preserve_source() {
        let dir = std::env::temp_dir().join(format!("ktav-finalize-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("input");
        fs::write(&path, "old").unwrap();
        let meta = fs::metadata(&path).unwrap();
        for stage in ["permissions", "sync", "cleanup"] {
            let error = replace(
                &path,
                &meta,
                b"old",
                |file| file.write_all(b"new"),
                |file, meta| {
                    if stage == "permissions" {
                        return Err(io::ErrorKind::PermissionDenied.into());
                    }
                    file.set_permissions(meta.permissions())?;
                    if stage == "sync" {
                        return Err(io::ErrorKind::WriteZero.into());
                    }
                    file.sync_all()
                },
                |tmp, _| {
                    assert_eq!(stage, "cleanup");
                    fs::remove_file(tmp)?;
                    Err(io::ErrorKind::Interrupted.into())
                },
            )
            .unwrap_err();
            match stage {
                "permissions" => assert_eq!(error.kind(), io::ErrorKind::PermissionDenied),
                "sync" => assert_eq!(error.kind(), io::ErrorKind::WriteZero),
                _ => {
                    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
                    assert!(error.to_string().contains("temporary file cleanup"));
                }
            }
            assert_eq!(fs::read(&path).unwrap(), b"old");
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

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
                &fs::metadata(&path).unwrap(),
                b"original",
                |file| {
                    file.write_all(b"part")?;
                    if partial {
                        return Err(io::ErrorKind::WriteZero.into());
                    }
                    file.write_all(b" two")
                },
                finish,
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
