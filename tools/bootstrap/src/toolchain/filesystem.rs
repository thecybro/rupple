use std::{
    env, fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Build a complete replacement beside the destination, then swap it into place.
/// A failed build leaves an existing installation untouched; a failed final rename
/// attempts to restore the previous directory.
pub(crate) fn replace_with_staged_directory(
    destination: &Path,
    build: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or_else(|| format!("installation path has no parent: {}", destination.display()))?;
    
    fs::create_dir_all(parent).map_err(display_io)?;
    
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
        .as_nanos();
    
    let staging = parent.join(format!(".rupple-stage-{}-{nonce}", std::process::id()));
    
    fs::create_dir(&staging).map_err(display_io)?;

    if let Err(error) = build(&staging) {
        let _ = remove_path(&staging);
        return Err(error);
    }

    let backup = parent.join(format!(".rupple-backup-{}-{nonce}", std::process::id()));
    let had_previous = match fs::symlink_metadata(destination) {
        Ok(_) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            let _ = remove_path(&staging);
            return Err(display_io(error));
        }
    };
    if had_previous {
        if let Err(error) = fs::rename(destination, &backup) {
            let _ = remove_path(&staging);
            return Err(display_io(error));
        }
    }
    if let Err(error) = fs::rename(&staging, destination) {
        let restore = if had_previous {
            fs::rename(&backup, destination).map_err(display_io)
        } else {
            Ok(())
        };
        let _ = remove_path(&staging);
        return match restore {
            Ok(()) => Err(format!(
                "cannot install completed toolchain at {}: {error}",
                destination.display()
            )),
            Err(restore_error) => Err(format!(
                "cannot install completed toolchain at {}: {error}; additionally failed to restore previous installation: {restore_error}",
                destination.display()
            )),
        };
    }
    if had_previous {
        remove_path(&backup).map_err(display_io)?;
    }
    Ok(())
}

fn remove_path(path: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_dir() && !metadata.file_type().is_symlink() => {
            fs::remove_dir_all(path)
        }
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
pub(crate) fn temporary_directory(prefix: &str) -> Result<PathBuf, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("system clock is before Unix epoch: {error}"))?
        .as_nanos();
    let path = env::temp_dir().join(format!("{prefix}-{}-{nonce}", std::process::id()));
    fs::create_dir(&path).map_err(display_io)?;
    Ok(path)
}

pub(crate) fn copy_tree(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.is_dir() {
        return Err(format!(
            "source directory does not exist: {}",
            source.display()
        ));
    }
    if destination.exists() {
        fs::remove_dir_all(destination).map_err(display_io)?;
    }
    
    fs::create_dir_all(destination).map_err(display_io)?;
    
    for entry in fs::read_dir(source).map_err(display_io)? {
        let entry = entry.map_err(display_io)?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        let kind = entry.file_type().map_err(display_io)?;
        
        if kind.is_dir() {
            copy_tree(&source_path, &destination_path)?;
        } else if kind.is_file() {
            fs::copy(&source_path, &destination_path).map_err(display_io)?;
        } else {
            return Err(format!(
                "unsupported file in source tree: {}",
                source_path.display()
            ));
        }
    }
    Ok(())
}
pub(crate) fn path_contains(directory: &Path) -> bool {
    env::var_os("PATH").is_some_and(|path| env::split_paths(&path).any(|part| part == directory))
}

pub(crate) fn display_io(error: std::io::Error) -> String {
    error.to_string()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_install_preserves_old_tree_on_failure_and_replaces_it_on_success() {
        let parent = env::temp_dir().join(format!(
            "rupple-staged-install-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        
        fs::create_dir_all(&parent).unwrap();
        
        let destination = parent.join("toolchain");
        
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("version"), "old").unwrap();

        let failed = replace_with_staged_directory(&destination, |staging| {
            fs::write(staging.join("version"), "partial").map_err(display_io)?;
            Err("test build failure".to_owned())
        });
        
        assert_eq!(failed, Err("test build failure".to_owned()));
        assert_eq!(
            fs::read_to_string(destination.join("version")).unwrap(),
            "old"
        );
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);

        replace_with_staged_directory(&destination, |staging| {
            fs::write(staging.join("version"), "new").map_err(display_io)
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(destination.join("version")).unwrap(),
            "new"
        );
        assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
        
        fs::remove_dir_all(parent).unwrap();
    }
}
