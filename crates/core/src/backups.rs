// SPDX-License-Identifier: GPL-3.0-only

//! The copies the app makes before it rewrites the title database

use crate::custom_install;
use anyhow::{Context, Result};
use std::{fs, path::{Path, PathBuf}};

fn all(data_dir: &Path) -> Vec<PathBuf> {
    let entries = |dir: PathBuf| fs::read_dir(dir).into_iter().flatten().flatten();
    let uninstalls = entries(data_dir.join("uninstall-backups")).map(|e| e.path());
    let databases = entries(custom_install::folder(data_dir))
        .filter(|e| e.file_name().to_string_lossy().starts_with("title.db.backup-"))
        .map(|e| e.path());
    uninstalls.chain(databases).collect()
}

pub fn count(data_dir: &Path) -> usize {
    all(data_dir).len()
}

/// Returns how many were deleted
pub fn delete_all(data_dir: &Path) -> Result<usize> {
    let backups = all(data_dir);
    for path in &backups {
        if path.is_dir() {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        }
        .with_context(|| format!("could not delete {}", path.display()))?;
    }
    Ok(backups.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_only_backups() {
        let data = tempfile::tempdir().unwrap();
        let tool = custom_install::folder(data.path());
        fs::create_dir_all(data.path().join("uninstall-backups/a")).unwrap();
        fs::create_dir_all(&tool).unwrap();
        fs::write(tool.join("title.db.backup-1"), "x").unwrap();
        fs::write(tool.join("boot9.bin"), "x").unwrap();

        assert_eq!(delete_all(data.path()).unwrap(), 2);
        assert_eq!(count(data.path()), 0);
        assert!(tool.join("boot9.bin").is_file());
    }
}
