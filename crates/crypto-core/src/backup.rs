use std::fs;
use std::path::{Path, PathBuf};

use crate::error::VaultError;

pub fn create_backup(source: &Path) -> Result<PathBuf, VaultError> {
    let backup_path = source.with_extension(format!(
        "{}.bak",
        source
            .extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default()
    ));
    fs::copy(source, &backup_path)?;
    Ok(backup_path)
}

pub fn restore_backup(backup_path: &Path, target_path: &Path) -> Result<(), VaultError> {
    if target_path.exists() {
        return Err(VaultError::InvalidFormat(format!(
            "target path already exists: {}",
            target_path.display()
        )));
    }
    fs::rename(backup_path, target_path)?;
    Ok(())
}

pub fn cleanup_backup(backup_path: &Path) -> Result<(), VaultError> {
    if !backup_path.exists() {
        return Ok(());
    }
    let path_str = backup_path.to_string_lossy();
    if !path_str.ends_with(".bak") {
        return Err(VaultError::InvalidFormat(format!(
            "not a backup file: {path_str}"
        )));
    }
    fs::remove_file(backup_path)?;
    Ok(())
}

pub fn scan_backups(dir: &Path) -> Vec<PathBuf> {
    let mut result = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.to_string_lossy().ends_with(".bak") {
                result.push(path);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_create_and_restore_backup() {
        let dir = std::env::temp_dir().join("cvault_test_backup");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let source = dir.join("test.txt");
        fs::write(&source, b"hello").unwrap();

        let backup = create_backup(&source).unwrap();
        assert!(backup.exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "hello");

        cleanup_backup(&backup).unwrap();
        assert!(!backup.exists());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_cleanup_non_bak_fails() {
        let dir = std::env::temp_dir().join("cvault_test_cleanup");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("somefile.txt");
        fs::write(&file, b"test").unwrap();
        let result = cleanup_backup(&file);
        assert!(result.is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_cleanup_nonexistent_ok() {
        let result = cleanup_backup(Path::new("/tmp/nonexistent.bak"));
        assert!(result.is_ok());
    }
}
