include!("../../file_save.rs");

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
            save(&path, &before, b"original", "new").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_file(alias).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        assert_eq!(
            save(&path, &before, b"original", "new").unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let readonly = fs::metadata(&path).unwrap();
        assert_eq!(
            save(&path, &readonly, b"original", "new")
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
            save(&path, &meta, &[b'a'; 8193], "new").unwrap_err().kind(),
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
