use std::ffi::OsString;
use std::path::PathBuf;

use crate::Error;

const SERVER_VARIABLE: &str = "APOLLO_REDIS_TEST_SERVER";

/// The `redis-server` or `valkey-server` binary, which also runs sentinels.
pub(crate) fn server() -> Result<PathBuf, Error> {
    find(
        std::env::var_os(SERVER_VARIABLE),
        std::env::var_os("PATH"),
        &["redis-server", "valkey-server"],
    )
    .ok_or(Error::BinaryNotFound {
        binary: "redis-server or valkey-server",
        variable: SERVER_VARIABLE,
    })
}

/// The path named by the variable when it is set, otherwise the first of `names` on `path`.
///
/// A variable naming a missing file is not found, rather than falling back to `PATH`, so a
/// mistyped path never silently selects a different server.
fn find(variable: Option<OsString>, path: Option<OsString>, names: &[&str]) -> Option<PathBuf> {
    if let Some(chosen) = variable {
        let chosen = PathBuf::from(chosen);
        return chosen.is_file().then_some(chosen);
    }
    let path = path?;
    names.iter().find_map(|name| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir_with(names: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        dir
    }

    #[test]
    fn variable_wins_over_path() {
        let chosen = dir_with(&["custom-server"]);
        let on_path = dir_with(&["redis-server"]);
        let found = find(
            Some(chosen.path().join("custom-server").into()),
            Some(on_path.path().into()),
            &["redis-server"],
        );
        assert_eq!(found, Some(chosen.path().join("custom-server")));
    }

    #[test]
    fn variable_naming_a_missing_file_does_not_fall_back_to_path() {
        let on_path = dir_with(&["redis-server"]);
        let found = find(
            Some("/nonexistent/redis-server".into()),
            Some(on_path.path().into()),
            &["redis-server"],
        );
        assert_eq!(found, None);
    }

    #[test]
    fn path_is_searched_in_name_order() {
        let first = dir_with(&["valkey-server"]);
        let second = dir_with(&["redis-server"]);
        let path = std::env::join_paths([first.path(), second.path()]).unwrap();
        let found = find(None, Some(path), &["redis-server", "valkey-server"]);
        assert_eq!(found, Some(second.path().join("redis-server")));
    }

    #[test]
    fn missing_server_error_names_the_variable() {
        let message = Error::BinaryNotFound {
            binary: "redis-server or valkey-server",
            variable: SERVER_VARIABLE,
        }
        .to_string();
        assert!(message.contains("APOLLO_REDIS_TEST_SERVER"), "{message}");
    }
}
