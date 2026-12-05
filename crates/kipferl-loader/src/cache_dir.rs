//! Selection and verification of the directories that hold files Kipferl is
//! about to execute.
//!
//! Failure model: another local user may pre-create any predictable name in a
//! shared directory, and a `sudo` run may leave directories owned by root or
//! try to write into a different user's home. A directory is therefore only
//! used after its owner and type are checked. When a check fails because
//! somebody else owns it, extraction moves to a freshly created private
//! directory instead of trusting or repairing the foreign one.

use std::env;
use std::fs::{self, DirBuilder};
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

const PRIVATE_MODE: u32 = 0o700;
const STICKY_BIT: u32 = 0o1000;
const OTHERS_WRITE_BIT: u32 = 0o002;
const NAME_ATTEMPTS: u32 = 64;

/// The process settings that decide where executable files are cached.
#[derive(Debug, Clone)]
pub struct CacheEnvironment {
    /// A nonempty `KIPFERL_CACHE_DIR`, which replaces the default locations.
    pub override_parent: Option<PathBuf>,
    /// `XDG_CACHE_HOME`; ignored unless it is an absolute path.
    pub xdg_cache_home: Option<PathBuf>,
    /// `HOME`; ignored unless it is an absolute path.
    pub home: Option<PathBuf>,
    /// Where per-user fallback and one-off private directories are created.
    pub temp_directory: PathBuf,
    /// The user that must own every directory Kipferl trusts.
    pub effective_user: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Claim {
    Ready,
    Foreign,
}

impl CacheEnvironment {
    /// Read the settings of the running process.
    #[must_use]
    pub fn from_process() -> Self {
        let variable = |name| {
            env::var_os(name)
                .filter(|value: &std::ffi::OsString| !value.is_empty())
                .map(PathBuf::from)
        };
        Self {
            override_parent: variable("KIPFERL_CACHE_DIR"),
            xdg_cache_home: variable("XDG_CACHE_HOME"),
            home: variable("HOME"),
            temp_directory: env::temp_dir(),
            effective_user: effective_user(),
        }
    }

    /// Run `use_parent` with the first cache parent that is safe to use.
    ///
    /// The order is `KIPFERL_CACHE_DIR` if set. Otherwise it is
    /// `$XDG_CACHE_HOME/kipferl` or `$HOME/.cache/kipferl`, then a per-user
    /// directory below the temporary directory when the home location is
    /// missing or cannot be written. A parent owned by another user is never
    /// used; a new private directory replaces it.
    ///
    /// # Errors
    /// Returns the error from `use_parent`, or an I/O error when an explicit
    /// `KIPFERL_CACHE_DIR` is unusable or no private directory can be created.
    pub fn with_parent<T>(
        &self,
        mut use_parent: impl FnMut(&Path) -> io::Result<T>,
    ) -> io::Result<T> {
        if let Some(parent) = &self.override_parent {
            return match claim_chosen(parent, self.effective_user)? {
                Claim::Ready => use_parent(parent),
                Claim::Foreign => use_parent(&self.fresh_directory()?),
            };
        }
        if let Some(parent) = self.user_parent() {
            match self.claim_user_parent(&parent) {
                Ok(Claim::Ready) => match use_parent(&parent) {
                    Err(error) if is_unwritable(&error) => {}
                    result => return result,
                },
                Ok(Claim::Foreign) => return use_parent(&self.fresh_directory()?),
                // A missing or read-only home falls back to the per-user
                // temporary directory below.
                Err(_) => {}
            }
        }
        let per_user = self
            .temp_directory
            .join(format!("kipferl-{}", self.effective_user));
        match claim_owned(&per_user, self.effective_user) {
            Ok(Claim::Ready) => use_parent(&per_user),
            Ok(Claim::Foreign) | Err(_) => use_parent(&self.fresh_directory()?),
        }
    }

    /// Return `parent/name` as a private directory, or a new private directory
    /// when another user owns that name.
    ///
    /// # Errors
    /// Returns an I/O error when the directory cannot be created or verified,
    /// including when the name is a file or symbolic link of this user.
    pub fn private_directory(&self, parent: &Path, name: &str) -> io::Result<PathBuf> {
        let directory = parent.join(name);
        match claim_owned(&directory, self.effective_user)? {
            Claim::Ready => Ok(directory),
            Claim::Foreign => self.fresh_directory(),
        }
    }

    /// Create a new, empty, private directory below the temporary directory.
    ///
    /// # Errors
    /// Returns an I/O error when no new directory can be created.
    pub fn fresh_directory(&self) -> io::Result<PathBuf> {
        create_private_directory(&self.temp_directory, "kipferl-private-")
    }

    fn user_parent(&self) -> Option<PathBuf> {
        let absolute = |path: &Option<PathBuf>| path.clone().filter(|path| path.is_absolute());
        absolute(&self.xdg_cache_home)
            .or_else(|| absolute(&self.home).map(|home| home.join(".cache")))
            .map(|cache| cache.join("kipferl"))
    }

    fn claim_user_parent(&self, parent: &Path) -> io::Result<Claim> {
        // `sudo` often keeps the caller's HOME. Creating the cache there would
        // leave a root-owned directory that the caller can never use again.
        if fs::symlink_metadata(parent).is_err()
            && let Some(existing) = parent
                .ancestors()
                .skip(1)
                .find_map(|ancestor| fs::metadata(ancestor).ok())
            && existing.uid() != self.effective_user
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "cache location belongs to another user",
            ));
        }
        claim_owned(parent, self.effective_user)
    }
}

/// Create `parent/<prefix><random>` with mode 0700, never reusing an entry.
///
/// # Errors
/// Returns an I/O error when the parent cannot be written.
pub fn create_private_directory(parent: &Path, prefix: &str) -> io::Result<PathBuf> {
    let names = RandomState::new();
    for attempt in 0..NAME_ATTEMPTS {
        let path = parent.join(format!(
            "{prefix}{}-{:016x}",
            std::process::id(),
            names.hash_one(attempt)
        ));
        match DirBuilder::new().mode(PRIVATE_MODE).create(&path) {
            Ok(()) => {
                // The umask may have removed owner permissions.
                fs::set_permissions(&path, fs::Permissions::from_mode(PRIVATE_MODE))?;
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("cannot create a private directory in {}", parent.display()),
    ))
}

/// The effective user ID of this process.
#[must_use]
pub fn effective_user() -> u32 {
    // SAFETY: `geteuid` takes no arguments, accesses no caller memory and is
    // documented never to fail.
    unsafe { libc::geteuid() }
}

// A directory that only Kipferl names: it must be a real directory of this
// user, and its permissions are restored to 0700.
fn claim_owned(path: &Path, user: u32) -> io::Result<Claim> {
    let created = DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_MODE)
        .create(path);
    let metadata = fs::symlink_metadata(path).map_err(|error| created.err().unwrap_or(error))?;
    if metadata.uid() != user {
        return Ok(Claim::Foreign);
    }
    if !metadata.is_dir() {
        return Err(not_a_directory(path));
    }
    if metadata.mode() & 0o7777 != PRIVATE_MODE {
        fs::set_permissions(path, fs::Permissions::from_mode(PRIVATE_MODE))?;
    }
    Ok(Claim::Ready)
}

// A directory the user named, possibly a symbolic link or a shared directory
// such as /tmp. Its permissions are left alone.
fn claim_chosen(path: &Path, user: u32) -> io::Result<Claim> {
    let created = DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_MODE)
        .create(path);
    let metadata = fs::metadata(path).map_err(|error| created.err().unwrap_or(error))?;
    if !metadata.is_dir() {
        return Err(not_a_directory(path));
    }
    let sticky = metadata.mode() & STICKY_BIT != 0;
    // In a sticky directory other users cannot rename or replace our entries.
    let own = metadata.uid() == user && (sticky || metadata.mode() & OTHERS_WRITE_BIT == 0);
    let system_shared = metadata.uid() == 0 && sticky;
    Ok(if own || system_shared {
        Claim::Ready
    } else {
        Claim::Foreign
    })
}

fn not_a_directory(path: &Path) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("cache path {} is not a directory", path.display()),
    )
}

fn is_unwritable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied
            | io::ErrorKind::ReadOnlyFilesystem
            | io::ErrorKind::StorageFull
            | io::ErrorKind::QuotaExceeded
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::test_support::TestDirectory;

    fn environment(root: &Path) -> CacheEnvironment {
        let temp_directory = root.join("tmp");
        let home = root.join("home");
        fs::create_dir(&temp_directory).expect("create temporary directory");
        fs::create_dir(&home).expect("create home");
        CacheEnvironment {
            override_parent: None,
            xdg_cache_home: None,
            home: Some(home),
            temp_directory,
            effective_user: effective_user(),
        }
    }

    fn selected(environment: &CacheEnvironment) -> PathBuf {
        environment
            .with_parent(|parent| Ok(parent.to_path_buf()))
            .expect("select a cache parent")
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).expect("metadata").mode() & 0o7777
    }

    #[test]
    fn prefers_an_absolute_xdg_cache_home_and_then_the_home_directory() {
        let root = TestDirectory::new("xdg order");
        let mut environment = environment(&root.path);
        let home_parent = root.path.join("home/.cache/kipferl");
        for ignored in [None, Some(PathBuf::from("relative/cache"))] {
            environment.xdg_cache_home = ignored;
            assert_eq!(selected(&environment), home_parent);
        }
        assert_eq!(mode(&home_parent), 0o700);
        assert!(!Path::new("relative/cache").exists());

        environment.xdg_cache_home = Some(root.path.join("xdg"));
        assert_eq!(selected(&environment), root.path.join("xdg/kipferl"));
    }

    #[test]
    fn restores_private_permissions_on_its_own_cache_parent() {
        let root = TestDirectory::new("loose parent");
        let environment = environment(&root.path);
        let parent = selected(&environment);
        fs::set_permissions(&parent, fs::Permissions::from_mode(0o777)).expect("loosen");
        assert_eq!(selected(&environment), parent);
        assert_eq!(mode(&parent), 0o700);
    }

    #[test]
    fn falls_back_to_a_per_user_directory_without_a_usable_home() {
        let root = TestDirectory::new("no home");
        let mut environment = environment(&root.path);
        let per_user = environment
            .temp_directory
            .join(format!("kipferl-{}", environment.effective_user));
        let file = root.path.join("file");
        fs::write(&file, b"not a directory").expect("write file");
        for home in [None, Some(PathBuf::from("relative")), Some(file)] {
            environment.home = home;
            assert_eq!(selected(&environment), per_user);
        }
        assert_eq!(mode(&per_user), 0o700);
    }

    #[test]
    fn retries_elsewhere_when_the_home_cache_cannot_be_written() {
        let root = TestDirectory::new("unwritable home");
        let environment = environment(&root.path);
        let home_parent = root.path.join("home/.cache/kipferl");
        let used = environment
            .with_parent(|parent| {
                if parent == home_parent {
                    Err(io::ErrorKind::ReadOnlyFilesystem.into())
                } else {
                    Ok(parent.to_path_buf())
                }
            })
            .expect("fall back");
        assert!(used.starts_with(&environment.temp_directory));
    }

    #[test]
    fn never_uses_a_directory_owned_by_another_user() {
        let root = TestDirectory::new("foreign owner");
        let mut environment = environment(&root.path);
        let home_parent = selected(&environment);
        // Files made by this test look foreign to any other effective user,
        // which is what `sudo` sees in its caller's cache.
        environment.effective_user = environment.effective_user.wrapping_add(1);
        let first = selected(&environment);
        let second = selected(&environment);
        assert_ne!(first, home_parent);
        assert_ne!(first, second);
        assert!(first.starts_with(&environment.temp_directory));
        assert_eq!(mode(&first), 0o700);

        environment.override_parent = Some(root.path.join("home"));
        let replaced = selected(&environment);
        assert!(replaced.starts_with(&environment.temp_directory));
    }

    #[test]
    fn does_not_create_a_cache_inside_another_users_home() {
        let root = TestDirectory::new("foreign home");
        let mut environment = environment(&root.path);
        environment.effective_user = environment.effective_user.wrapping_add(1);
        let used = selected(&environment);
        assert!(used.starts_with(&environment.temp_directory));
        assert!(!root.path.join("home/.cache").exists());
    }

    #[test]
    fn replaces_a_squatted_per_user_directory() {
        let root = TestDirectory::new("squatted");
        let mut environment = environment(&root.path);
        environment.home = None;
        let target = root.path.join("target");
        fs::create_dir(&target).expect("create target");
        let per_user = environment
            .temp_directory
            .join(format!("kipferl-{}", environment.effective_user));
        symlink(&target, &per_user).expect("squat per-user directory");
        let used = selected(&environment);
        assert_ne!(used, per_user);
        assert!(used.starts_with(&environment.temp_directory));
        assert_eq!(fs::read_dir(&target).expect("read target").count(), 0);
    }

    #[test]
    fn keeps_the_permissions_of_a_chosen_directory_and_rejects_exposed_ones() {
        let root = TestDirectory::new("chosen");
        let mut environment = environment(&root.path);
        let chosen = root.path.join("chosen");
        fs::create_dir(&chosen).expect("create chosen");
        for (permissions, trusted) in [(0o755, true), (0o1777, true), (0o777, false)] {
            fs::set_permissions(&chosen, fs::Permissions::from_mode(permissions)).expect("chmod");
            environment.override_parent = Some(chosen.clone());
            assert_eq!(selected(&environment) == chosen, trusted, "{permissions:o}");
            assert_eq!(mode(&chosen), permissions);
        }
    }
}
