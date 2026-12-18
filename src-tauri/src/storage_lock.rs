//! Cross-process exclusion. The file is never removed while locked.
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

pub(crate) fn reject_reparse(path: &Path, directory: bool) -> Result<(), String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Caminho de bloqueio inseguro.".into());
        }
    }
    if meta.file_type().is_symlink()
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        }
    {
        return Err("Caminho de bloqueio inseguro.".into());
    }
    Ok(())
}

pub(crate) fn acquire_at(root: &Path, name: &str) -> Result<File, String> {
    reject_reparse(root, true)?;
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let path = root.join(name);
    reject_reparse(&path, false)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| e.to_string())?;
    file.try_lock().map_err(|e| {
        format!("Outra operação está em andamento ou o bloqueio está indisponível: {e}")
    })?;
    Ok(file)
}

/// Lock directory. Em Dev Sandbox os locks ficam isolados sob PonkanDevData; em
/// Dev Live o lock de operação é o MESMO da versão publicada (PonkanLocks), para
/// serializar escritas concorrentes na configuração real do jogo.
pub(crate) fn locks_root() -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    if crate::dev_env::is_sandbox() {
        if let Some(p) = std::env::var_os("PONKAN_LOCKS_ROOT") {
            return Ok(PathBuf::from(p));
        }
        return Ok(crate::profiles::data_root()?.join("locks"));
    }
    let base = std::env::var_os("LOCALAPPDATA").ok_or("AppData não encontrado")?;
    Ok(Path::new(&base).join("PonkanLocks"))
}

pub(crate) fn acquire_game() -> Result<File, String> {
    acquire_at(&locks_root()?, "riot.lock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[test]
    fn lock_is_exclusive_until_released() {
        let root = TempDir::new("lock");
        let first = acquire_at(root.path(), "riot.lock").unwrap();
        assert!(acquire_at(root.path(), "riot.lock").is_err());
        drop(first);
        assert!(acquire_at(root.path(), "riot.lock").is_ok());
    }

    #[test]
    fn lock_creates_missing_root() {
        let root = TempDir::new("lock");
        let nested = root.path().join("nested");
        let _guard = acquire_at(&nested, "x.lock").unwrap();
        assert!(nested.join("x.lock").exists());
    }
}
