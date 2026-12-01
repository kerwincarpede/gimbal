//! A user-owned PATH entry follows the installed application through upgrades.

use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
};

fn set_link(link: &Path, target: &Path, install: bool) -> io::Result<()> {
    if install {
        fs::create_dir_all(link.parent().unwrap())?;
        match symlink(target, link) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err),
        }
    }
    match fs::read_link(link) {
        Ok(existing) if existing == target => {
            if !install {
                fs::remove_file(link)?
            }
            Ok(())
        }
        Err(err) if !install && err.kind() == io::ErrorKind::NotFound => Ok(()),
        _ => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "Unrelated executable at {}; leaving it in place.",
                link.display()
            ),
        )),
    }
}

pub(super) fn change(install: bool) -> Result<(), String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .ok_or("HOME must be absolute")?;
    let link = home.join(".local/bin/nimble");
    #[cfg(target_os = "linux")]
    let image = env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    #[cfg(not(target_os = "linux"))]
    let image = None;
    let target = match image {
        Some(path) => path,
        // macOS may return the invocation symlink from current_exe. Resolve it
        // before deciding whether this is our link or a package-managed binary.
        None => env::current_exe()
            .and_then(fs::canonicalize)
            .map_err(|err| err.to_string())?,
    };
    if link == target {
        return if install {
            Ok(())
        } else {
            Err("Remove the app with its package manager.".into())
        };
    }
    set_link(&link, &target, install).map_err(|err| err.to_string())?;
    if install {
        println!(
            "Installed {}. Include {} in PATH.",
            link.display(),
            link.parent().unwrap().display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_follows_in_place_upgrade_and_removes_only_our_link() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("bundle/nimble");
        let link = dir.path().join("bin/nimble");
        fs::create_dir(target.parent().unwrap()).unwrap();
        fs::write(&target, "old").unwrap();
        set_link(&link, &target, true).unwrap();
        fs::write(&target, "new").unwrap();
        set_link(&link, &target, true).unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "new");
        set_link(&link, &target, false).unwrap();
        fs::write(&link, "another command").unwrap();
        assert!(set_link(&link, &target, true).is_err());
        assert!(set_link(&link, &target, false).is_err());
        assert_eq!(fs::read_to_string(&link).unwrap(), "another command");
    }
}
