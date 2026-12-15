use std::{fs, io, path::Path};

use domain::shared::model_values::SafeFileName;

use super::layout::Layout;
use crate::shared::model_paths::pin_absolute;

/// Clear disposable tool caches while the installation is idle. The adjacent
/// uv-python directory holds managed interpreters and HF_HOME can contain tokens.
pub fn clear_portable_caches(root: &Path) -> io::Result<()> {
    if !root.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let cache = Layout::new(root).cache_dir();
    let hf = cache.join("hf");
    let mut targets = Vec::new();
    for (path, names) in [(cache, ["uv", "pip"]), (hf, ["hub", "xet"])] {
        let parent = match pin_absolute(&path) {
            Ok(parent) => parent,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for name in names {
            let component = SafeFileName::new(name).expect("valid cache directory name");
            match parent.child(&component, false) {
                Ok(_) => targets.push((parent.clone(), name)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            }
        }
    }

    // Keep parents pinned throughout deletion. HF snapshots and uv caches can
    // contain legitimate symlinks. remove_dir_all unlinks them without following.
    for (parent, name) in targets {
        fs::remove_dir_all(parent.anchored_path().join(name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_is_idempotent_and_limited_to_disposable_caches() {
        let root = tempfile::tempdir().unwrap();
        let cache = Layout::new(root.path()).cache_dir();
        clear_portable_caches(root.path()).unwrap();
        assert!(!cache.exists());
        let disposable = ["uv", "pip", "hf/hub", "hf/xet"];
        let kept = [
            "uv-python/python.exe",
            "hf/token",
            "hf/home/settings",
            "constraints-env.txt",
            "torch/checkpoints/model",
        ];
        for name in disposable {
            let dir = cache.join(name).join("nested");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("file"), "cached").unwrap();
        }
        for name in kept {
            let path = cache.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "keep").unwrap();
        }
        clear_portable_caches(root.path()).unwrap();
        clear_portable_caches(root.path()).unwrap();
        for name in disposable {
            assert!(!cache.join(name).exists());
        }
        for name in kept {
            assert_eq!(fs::read_to_string(cache.join(name)).unwrap(), "keep");
        }
    }

    #[test]
    fn refuses_redirected_cache_paths_and_never_follows_nested_links() {
        for name in ["hf", "hf/hub", "hf/hub/snapshot"] {
            let root = tempfile::tempdir().unwrap();
            let outside = tempfile::tempdir().unwrap();
            let mut link = Layout::new(root.path()).cache_dir();
            link.extend(Path::new(name).iter());
            fs::create_dir_all(link.parent().unwrap()).unwrap();
            fs::create_dir(outside.path().join("hub")).unwrap();
            let marker = outside.path().join("hub/model");
            fs::write(&marker, "keep").unwrap();
            #[cfg(unix)]
            std::os::unix::fs::symlink(outside.path(), &link).unwrap();
            #[cfg(windows)]
            assert!(
                std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(&link)
                    .arg(outside.path())
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            let result = clear_portable_caches(root.path());
            if name == "hf/hub/snapshot" {
                result.unwrap();
                assert!(!link.exists());
            } else {
                assert!(result.is_err());
            }
            assert_eq!(fs::read_to_string(marker).unwrap(), "keep");
        }
    }
}
