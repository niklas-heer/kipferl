//! Files and directories that must disappear when their owner does.
//!
//! `tempfile` hands out a `Guard` for each of them. The guard deletes its path
//! when the program asks for it, when the guard is garbage collected, or when
//! the process exits, whichever happens first.
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::filesystem_core::path_argument;
use super::py_api::{
    Py, bind, callback, drop_state, method, module, new_module, new_object, new_type, object_type,
    raise,
};

struct Entry {
    path: PathBuf,
    /// A forked child must not delete its parent's files.
    owner: u32,
}

static ENTRIES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

fn entries() -> MutexGuard<'static, Vec<Entry>> {
    ENTRIES.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Guard(PathBuf);

impl Drop for Guard {
    fn drop(&mut self) {
        if forget(&self.0) {
            let _ = remove(&self.0);
        }
    }
}

fn forget(path: &Path) -> bool {
    let mut entries = entries();
    let before = entries.len();
    entries.retain(|entry| entry.path != path);
    entries.len() != before
}

/// Delete a file or a whole tree. Links are never followed.
fn remove(path: &Path) -> io::Result<()> {
    let status = fs::symlink_metadata(path)?;
    if !status.is_dir() {
        return fs::remove_file(path);
    }
    if fs::remove_dir_all(path).is_ok() {
        return Ok(());
    }
    // A directory without write permission keeps its content; the owner may
    // still open it up.
    unlock(path);
    fs::remove_dir_all(path)
}

fn unlock(directory: &Path) {
    let _ = fs::set_permissions(directory, fs::Permissions::from_mode(0o700));
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unlock(&entry.path());
        }
    }
}

/// Delete everything that is still registered. Runs when the process exits.
pub fn remove_all() {
    let owner = std::process::id();
    let leftover = std::mem::take(&mut *entries());
    for entry in leftover {
        if entry.owner == owner {
            let _ = remove(&entry.path);
        }
    }
}

callback!(guard, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    let path = path.path();
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let guard_type = module(c"_temporary")
        .and_then(|module| module.dict_attribute(c"Guard"))
        .and_then(|class| class.as_type())
        .ok_or_else(|| {
            raise(
                super::py_api::Error::Runtime,
                "_temporary is not initialized",
            )
        })?;
    entries().push(Entry {
        path: path.clone(),
        owner: std::process::id(),
    });
    Ok(new_object(guard_type, Guard(path)).to_py())
});

callback!(detach, |arguments| {
    let guard = arguments.get(0)?;
    // SAFETY: only `guard` creates instances of this type.
    let guard = unsafe { guard.state::<Guard>() };
    Ok(Py::Bool(forget(&guard.0)))
});

callback!(remove_path, |arguments| {
    let path = path_argument(arguments.get(0)?)?;
    Ok(Py::Bool(remove(path.path()).is_ok()))
});

/// Create the `_temporary` module that `tempfile` builds on.
pub fn register() {
    let module = new_module(c"_temporary");
    let value_type = new_type(module, c"Guard", object_type(), Some(drop_state::<Guard>));
    method(value_type, c"detach", detach);
    bind(module, c"guard(path)", guard);
    bind(module, c"remove(path)", remove_path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_locked_trees_but_not_link_targets() {
        let root = std::env::temp_dir().join(format!("kipferl-temporary-{}", std::process::id()));
        let outside = root.join("outside");
        let tree = root.join("tree");
        fs::create_dir_all(tree.join("locked")).expect("create tree");
        fs::create_dir_all(&outside).expect("create outside");
        fs::write(outside.join("keep"), b"x").expect("write outside");
        fs::write(tree.join("locked/file"), b"x").expect("write inside");
        std::os::unix::fs::symlink(&outside, tree.join("link")).expect("link");
        fs::set_permissions(tree.join("locked"), fs::Permissions::from_mode(0o500))
            .expect("lock directory");

        remove(&tree).expect("remove tree");

        assert!(!tree.exists());
        assert!(outside.join("keep").exists());
        remove(&root).expect("clean up");
    }
}
