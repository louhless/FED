//! Blocking filesystem primitives intended to be called by background workers.
use anyhow::{Context, Result, bail};
use ropey::Rope;
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint(pub blake3::Hash);

pub struct LoadedFile {
    pub path: PathBuf,
    pub text: Rope,
    pub bom: bool,
    pub fingerprint: Fingerprint,
}

pub fn fingerprint(path: &Path) -> Result<Fingerprint> {
    let mut file = fs::File::open(path)?;
    let mut hash = blake3::Hasher::new();
    let mut buffer = [0; 65536];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(Fingerprint(hash.finalize()))
}

pub fn load(path: &Path) -> Result<LoadedFile> {
    let path = path.canonicalize().context("Cannot resolve file path")?;
    let bytes = fs::read(&path).with_context(|| format!("Cannot open {}", path.display()))?;
    if bytes.contains(&0) {
        bail!("This file is binary or UTF-16. FED currently edits UTF-8 files only.");
    }
    let bom = bytes.starts_with(&[0xef, 0xbb, 0xbf]);
    let text = std::str::from_utf8(if bom { &bytes[3..] } else { &bytes })
        .context("This file is not valid UTF-8; it has not been modified")?;
    Ok(LoadedFile {
        path,
        text: Rope::from_str(text),
        bom,
        fingerprint: Fingerprint(blake3::hash(&bytes)),
    })
}

/// Writes a sibling temporary file, flushes it, and atomically replaces the destination.
/// Refuses to overwrite changed-on-disk content. A missing expected fingerprint means create-only.
pub fn save(
    path: &Path,
    text: &Rope,
    bom: bool,
    expected: Option<&Fingerprint>,
) -> Result<Fingerprint> {
    if path.is_symlink() {
        bail!("Save through a symbolic link is not supported; open its target instead");
    }
    if path.exists() {
        match expected {
            Some(expected) if fingerprint(path)? == *expected => {}
            _ => bail!(
                "File changed on disk or already exists. Use Save As to preserve both versions."
            ),
        }
    } else if expected.is_some() {
        bail!("File was removed on disk. Use Save As to restore it.");
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(metadata) = fs::metadata(path) {
        temp.as_file().set_permissions(metadata.permissions())?;
    }
    let mut hash = blake3::Hasher::new();
    if bom {
        temp.write_all(&[0xef, 0xbb, 0xbf])?;
        hash.update(&[0xef, 0xbb, 0xbf]);
    }
    for chunk in text.chunks() {
        temp.write_all(chunk.as_bytes())?;
        hash.update(chunk.as_bytes());
    }
    temp.flush()?;
    temp.as_file().sync_all()?;
    // Recheck after writing the temporary file to narrow the external modification race.
    if let Some(expected) = expected {
        if fingerprint(path)? != *expected {
            bail!("File changed while saving. The destination was not replaced.");
        }
        temp.persist(path).map_err(|e| e.error)?;
    } else {
        temp.persist_noclobber(path).map_err(|e| e.error)?;
    }
    Ok(Fingerprint(hash.finalize()))
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
}

pub fn list_directory(path: &Path) -> Result<Vec<Entry>> {
    let mut entries = fs::read_dir(path)?
        .map(|entry| {
            let entry = entry?;
            Ok(Entry {
                directory: entry.file_type()?.is_dir(),
                path: entry.path(),
            })
        })
        .collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by(|a, b| {
        b.directory
            .cmp(&a.directory)
            .then_with(|| a.path.file_name().cmp(&b.path.file_name()))
    });
    Ok(entries)
}

/// Restrict explorer mutations to a single name within a known directory.
pub fn child_path(parent: &Path, name: &str) -> Result<PathBuf> {
    if name.trim().is_empty() || name.contains(['/', '\\', ':', '\0']) || matches!(name, "." | "..")
    {
        bail!("Enter a single file or folder name without path separators");
    }
    Ok(parent.join(name))
}

/// Remap an open path after a file or ancestor directory is renamed.
pub fn relocated_path(path: &Path, old: &Path, new: &Path) -> Option<PathBuf> {
    let suffix = path.strip_prefix(old).ok()?;
    Some(if suffix.as_os_str().is_empty() {
        new.to_owned()
    } else {
        new.join(suffix)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename_remaps_files_without_a_trailing_separator() {
        assert_eq!(
            relocated_path(
                Path::new("project/old.rs"),
                Path::new("project/old.rs"),
                Path::new("project/new.rs")
            )
            .unwrap()
            .as_os_str(),
            std::ffi::OsStr::new("project/new.rs")
        );
        assert_eq!(
            relocated_path(
                Path::new("old/src/main.rs"),
                Path::new("old"),
                Path::new("new")
            ),
            Some(PathBuf::from("new/src/main.rs"))
        );
        assert!(
            relocated_path(Path::new("other/file"), Path::new("old"), Path::new("new")).is_none()
        );
    }
    #[test]
    fn bom_crlf_roundtrip_and_external_change_protection() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("utf8.txt");
        let original = b"\xef\xbb\xbfhello\r\nworld\r\n";
        fs::write(&path, original)?;
        let file = load(&path)?;
        save(&path, &file.text, file.bom, Some(&file.fingerprint))?;
        assert_eq!(fs::read(&path)?, original);
        fs::write(&path, "external change")?;
        assert!(save(&path, &file.text, file.bom, Some(&file.fingerprint)).is_err());
        assert_eq!(fs::read_to_string(&path)?, "external change");
        Ok(())
    }
    #[test]
    fn invalid_utf8_and_binary_are_rejected() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("binary");
        fs::write(&path, [0xff, 0xfe])?;
        assert!(load(&path).is_err());
        fs::write(&path, [0, 1, 2])?;
        assert!(load(&path).is_err());
        assert!(child_path(dir.path(), "../escape").is_err());
        Ok(())
    }
    #[test]
    fn creating_existing_file_never_clobbers() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("new.rs");
        let text = Rope::from_str("fn main() {}\n");
        save(&path, &text, false, None)?;
        assert!(save(&path, &Rope::new(), false, None).is_err());
        assert_eq!(load(&path)?.text, text);
        Ok(())
    }
}
