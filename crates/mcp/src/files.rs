//! What the server may read and write: explicit paths with a known extension,
//! and no overwriting of a file whose content it has not seen.

use std::{
    collections::HashMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use neoloop_core::{FileState, file_state, replace_file};

pub const MODEL_EXTENSION: &str = ".neoloop.json";
pub const SQL_EXTENSION: &str = ".sql";

/// The files read or written by the server, with the content they then had.
#[derive(Default)]
pub struct Files {
    known: HashMap<PathBuf, Vec<u8>>,
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.len() > extension.len() && name.to_ascii_lowercase().ends_with(extension)
        })
}

/// The file that `path` designates, links followed.
pub fn resolve(path: &str, extension: &str) -> Result<PathBuf, String> {
    let path = Path::new(path);
    let refuse = |reason: &str| Err(format!("`{}` {reason}", path.display()));
    if !path.is_absolute() {
        return refuse("is not an absolute path");
    }
    if !has_extension(path, extension) {
        return refuse(&format!("does not end with `{extension}`"));
    }
    let cannot = |error: io::Error| format!("cannot access `{}`: {error}", path.display());
    match fs::symlink_metadata(path) {
        Ok(_) => {
            let target = fs::canonicalize(path).map_err(cannot)?;
            if !has_extension(&target, extension) {
                return refuse(&format!(
                    "links to a file that does not end with `{extension}`"
                ));
            }
            if !target.is_file() {
                return refuse("is not a file");
            }
            Ok(target)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
                return refuse("is not a file path");
            };
            Ok(fs::canonicalize(parent).map_err(cannot)?.join(name))
        }
        Err(error) => Err(cannot(error)),
    }
}

impl Files {
    /// Record the content of a file that was read.
    pub fn remember(&mut self, target: PathBuf, content: Vec<u8>) {
        self.known.insert(target, content);
    }

    /// Write `content` to a new file, or to one that still holds what the
    /// server last read or wrote there.
    pub fn write(&mut self, target: &Path, content: &[u8]) -> Result<(), String> {
        let cannot = |error: io::Error| format!("cannot write `{}`: {error}", target.display());
        let exists = target.try_exists().map_err(cannot)?;
        if exists {
            let Some(known) = self.known.get(target) else {
                return Err(format!(
                    "`{}` already exists and was not opened by this server: choose another path",
                    target.display()
                ));
            };
            if file_state(target, known).map_err(cannot)? != FileState::Unchanged {
                return Err(format!(
                    "`{}` was changed by another program since the server last saw it: \
                     open it again or choose another path",
                    target.display()
                ));
            }
            replace_file(target, content).map_err(cannot)?;
        } else {
            let mut file = fs::File::create_new(target).map_err(cannot)?;
            file.write_all(content).map_err(cannot)?;
        }
        self.remember(target.to_owned(), content.to_vec());
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_link_cannot_reach_a_file_of_another_kind() {
        let directory = std::env::temp_dir().join(format!("neoloop-link-{}", std::process::id()));
        fs::create_dir(&directory).expect("a new temporary directory");
        fs::write(directory.join("secret"), "secret").expect("written");
        let link = directory.join("a.neoloop.json");
        std::os::unix::fs::symlink(directory.join("secret"), &link).expect("linked");

        let linked = resolve(link.to_str().expect("UTF-8"), MODEL_EXTENSION);
        fs::remove_file(directory.join("secret")).expect("removed");
        let dangling = resolve(link.to_str().expect("UTF-8"), MODEL_EXTENSION);

        fs::remove_dir_all(&directory).expect("removable");
        assert!(linked.is_err());
        assert!(dangling.is_err());
    }
}
