use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) fn save(
    path: &Path,
    meta: &Metadata,
    original: &[u8],
    formatted: &str,
) -> io::Result<()> {
    replace(
        path,
        meta,
        original,
        |file| file.write_all(formatted.as_bytes()),
        finish,
        |a, b| fs::rename(a, b),
    )
}

fn conflict() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "input changed before replacement; refusing to overwrite",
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
    with_temp(path, |mut file, tmp| {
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
        commit(tmp, path)
    })
    .map(|_| ())
}

// Временный файл создаётся рядом с целью, без перезаписи чужих файлов.
pub(super) fn with_temp(
    path: &Path,
    operation: impl FnOnce(File, &Path) -> io::Result<()>,
) -> io::Result<std::path::PathBuf> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    for attempt in 0..64 {
        let tmp = path.with_file_name(format!(".ktav-fmt-{}-{attempt}.tmp", std::process::id()));
        if tmp == path {
            continue;
        }
        let file = match options.open(&tmp) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = operation(file, &tmp);
        if let Err(error) = result {
            if let Err(cleanup) = fs::remove_file(&tmp) {
                return Err(io::Error::new(
                    error.kind(),
                    format!("{error}; temporary file cleanup: {cleanup}"),
                ));
            }
            return Err(error);
        }
        return Ok(tmp);
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot reserve a temporary file",
    ))
}

#[cfg(test)]
include!("file_save_tests.rs");
