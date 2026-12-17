//! Folders for downloaded update packages that no other user can touch (updates-S33).
//!
//! A package that waits for the next start is applied by the app, so whoever can write into its folder could have the app install
//! their file. The folders here are the person's own: created `0700`, checked with `symlink_metadata` (a link is never followed), owned
//! by the user that runs the app, and closed to group and others. A folder that is not (somebody else made it first, a link, mode 0777)
//! is refused: the updater says why and does not run, it never uses the folder.

use std::fs;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The user that runs this process.
pub fn current_uid() -> u32 {
    // SAFETY: `geteuid` has no arguments and cannot fail.
    unsafe { libc::geteuid() }
}

/// `$XDG_CACHE_HOME`, else `$HOME/.cache`; `None` when neither is set (an empty value counts as not set). There is no fallback to `/tmp`:
/// a folder every user can write in is the very thing this module keeps packages out of.
pub fn cache_base() -> Option<PathBuf> {
    cache_base_of(std::env::var_os("XDG_CACHE_HOME"), std::env::var_os("HOME"))
}

/// [`cache_base`] over given values (the tests do not touch the environment).
pub fn cache_base_of(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let set = |v: Option<std::ffi::OsString>| v.filter(|v| !v.is_empty());
    set(xdg)
        .map(PathBuf::from)
        .or_else(|| set(home).map(|home| PathBuf::from(home).join(".cache")))
        .filter(|base| base.is_absolute())
}

fn closed(mode: u32, mask: u32) -> bool {
    mode & mask == 0
}

/// Check one existing folder: a real folder (not a link), owned by `me`, and with no group or other access (`private`) or at least no
/// group or other write (`!private`).
pub fn check_folder(path: &Path, me: u32, private: bool) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("{} is a link", path.display()));
    }
    if !meta.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    if meta.uid() != me {
        return Err(format!(
            "{} belongs to another user (uid {})",
            path.display(),
            meta.uid()
        ));
    }
    let mode = meta.mode() & 0o7777;
    if !closed(mode, if private { 0o077 } else { 0o022 }) {
        return Err(format!(
            "{} is open to other users (mode {:04o})",
            path.display(),
            mode
        ));
    }
    Ok(())
}

/// The folder `base/parts[0]/parts[1]/...`, every part created `0700` when it is missing and every part checked ([`check_folder`],
/// `private`). `base` itself must exist and be the user's: it may be reached through a link (a person's `~/.cache` can be one), but it
/// must be owned by `me` and not writable by others (a group-writable `~/.cache` is normal where every user has a group of their own, as
/// on Ubuntu, so the group bit is left alone there). Any part that fails is an `Err` saying which, and nothing under it is used.
pub fn ensure_private_dir(base: &Path, parts: &[&str], me: u32) -> Result<PathBuf, String> {
    let meta = fs::metadata(base).map_err(|e| format!("{}: {e}", base.display()))?;
    if !meta.is_dir() || meta.uid() != me || !closed(meta.mode() & 0o7777, 0o002) {
        return Err(format!(
            "{} is not a folder of this user that others cannot write in",
            base.display()
        ));
    }
    let mut dir = base.to_path_buf();
    for part in parts {
        dir.push(part);
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
        check_folder(&dir, me, true)?;
    }
    Ok(dir)
}

/// The folder `dir`, made and checked as [`ensure_private_dir`]: the nearest part of the path that exists is the base (it must be the
/// user's and closed to others), and each part below it is made `0700` and checked.
pub fn ensure_private_path(dir: &Path, me: u32) -> Result<PathBuf, String> {
    let mut parts: Vec<String> = Vec::new();
    let mut base = dir;
    while fs::metadata(base).is_err() {
        let name = base
            .file_name()
            .ok_or_else(|| format!("{} has no existing parent", dir.display()))?;
        parts.push(name.to_string_lossy().into_owned());
        base = base
            .parent()
            .ok_or_else(|| format!("{} has no existing parent", dir.display()))?;
    }
    parts.reverse();
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    if refs.is_empty() {
        // the folder is there already: check it as it is
        check_folder(dir, me, true)?;
        return Ok(dir.to_path_buf());
    }
    ensure_private_dir(base, &refs, me)
}

/// Open `path` for writing as a new file: an old file or link at that name is removed first (removing a link removes the link, not what
/// it points at), and the open itself refuses to follow a link and to reuse a file, so a link planted between the two writes nothing.
pub fn create_new_file(path: &Path) -> io::Result<fs::File> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => {
            return Err(io::Error::other(format!("{} is a folder", path.display())))
        }
        Ok(_) => fs::remove_file(path)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    fn me() -> u32 {
        current_uid()
    }

    #[test]
    fn case_updr_49_a_private_folder_is_made_0700_and_checked_part_by_part() {
        let tmp = tempfile::tempdir().unwrap();
        let dir =
            ensure_private_dir(tmp.path(), &["colima-desk", "velopack", "packages"], me()).unwrap();
        assert_eq!(dir, tmp.path().join("colima-desk/velopack/packages"));
        for part in [
            "colima-desk",
            "colima-desk/velopack",
            "colima-desk/velopack/packages",
        ] {
            let mode = fs::metadata(tmp.path().join(part)).unwrap().mode() & 0o7777;
            assert_eq!(mode, 0o700, "{part}");
        }
        // the second call finds the same folders and is fine
        assert_eq!(
            ensure_private_dir(tmp.path(), &["colima-desk", "velopack", "packages"], me()).unwrap(),
            dir
        );
    }

    #[test]
    fn case_updr_49_a_folder_open_to_others_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        // what a second user's `mkdir -m 777` leaves: ours by name, open to everybody
        let open = tmp.path().join("colima-desk");
        fs::create_dir(&open).unwrap();
        fs::set_permissions(&open, fs::Permissions::from_mode(0o777)).unwrap();
        let err = ensure_private_dir(tmp.path(), &["colima-desk", "velopack"], me()).unwrap_err();
        assert!(err.contains("open to other users"), "{err}");
        assert!(
            !open.join("velopack").exists(),
            "nothing was made inside it"
        );
        // a group-readable folder is refused too: it is ours alone or it is not used
        fs::set_permissions(&open, fs::Permissions::from_mode(0o750)).unwrap();
        assert!(ensure_private_dir(tmp.path(), &["colima-desk"], me()).is_err());
    }

    #[test]
    fn case_updr_49_a_folder_of_another_user_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let theirs = tmp.path().join("colima-desk");
        fs::create_dir(&theirs).unwrap();
        fs::set_permissions(&theirs, fs::Permissions::from_mode(0o700)).unwrap();
        // the same folder, looked at by a user with another uid
        let err = ensure_private_dir(tmp.path(), &["colima-desk"], me() + 1).unwrap_err();
        assert!(
            err.contains("another user") || err.contains("cannot write"),
            "{err}"
        );
        // and a base that belongs to another user is refused before anything is made
        assert!(ensure_private_dir(tmp.path(), &["x"], me() + 1).is_err());
        assert!(!tmp.path().join("x").exists());
    }

    #[test]
    fn case_updr_49_a_link_in_place_of_the_folder_is_refused_and_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let elsewhere = tmp.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o700)).unwrap();
        symlink(&elsewhere, tmp.path().join("colima-desk")).unwrap();
        let err = ensure_private_dir(tmp.path(), &["colima-desk", "velopack"], me()).unwrap_err();
        assert!(err.contains("is a link"), "{err}");
        assert!(
            fs::read_dir(&elsewhere).unwrap().next().is_none(),
            "nothing was made behind the link"
        );
    }

    #[test]
    fn case_updr_49_the_cache_base_never_falls_back_to_tmp() {
        use std::ffi::OsString;
        let os = |t: &str| Some(OsString::from(t));
        assert_eq!(cache_base_of(None, None), None);
        assert_eq!(cache_base_of(os(""), os("")), None);
        assert_eq!(cache_base_of(None, os("relative")), None);
        assert_eq!(
            cache_base_of(None, os("/home/someone")),
            Some(PathBuf::from("/home/someone/.cache"))
        );
        assert_eq!(
            cache_base_of(os("/var/cache/x"), os("/home/someone")),
            Some(PathBuf::from("/var/cache/x"))
        );
        assert_eq!(
            cache_base_of(os(""), os("/home/someone")),
            Some(PathBuf::from("/home/someone/.cache"))
        );
    }

    #[test]
    fn case_updr_49_a_planted_link_at_the_download_name_is_replaced_not_written_through() {
        let tmp = tempfile::tempdir().unwrap();
        let victim = tmp.path().join("victim");
        fs::write(&victim, b"precious").unwrap();
        let name = tmp.path().join("pkg.partial");
        symlink(&victim, &name).unwrap();
        let mut file = create_new_file(&name).unwrap();
        std::io::Write::write_all(&mut file, b"download").unwrap();
        drop(file);
        assert_eq!(fs::read(&victim).unwrap(), b"precious");
        assert_eq!(fs::read(&name).unwrap(), b"download");
        assert!(!fs::symlink_metadata(&name)
            .unwrap()
            .file_type()
            .is_symlink());
    }
}
