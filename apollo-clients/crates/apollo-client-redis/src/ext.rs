//! Extension traits for deriving OTel operation names from raw Redis types.

/// Derive the OTel `db.operation.name` for a single [`redis::Cmd`].
///
/// Returns the uppercased command verb (e.g. `"GET"`, `"SET"`), or `"UNKNOWN"`
/// if the command is empty or its name is not valid UTF-8.
pub trait CmdExt {
    /// The OTel `db.operation.name` for this command (e.g. `"GET"`, `"SET"`).
    fn operation(&self) -> String;
}

impl CmdExt for redis::Cmd {
    fn operation(&self) -> String {
        cmd_operation(self)
    }
}

/// Derive the OTel `db.operation.name` for a [`redis::Pipeline`].
///
/// The name follows OTel DB semantic conventions:
/// - If all commands share the same verb, the name is `"PIPELINE <VERB>"` or
///   `"MULTI <VERB>"` (e.g. `"PIPELINE GET"`, `"MULTI SET"`).
/// - Otherwise it is just `"PIPELINE"` or `"MULTI"`.
/// - An empty pipeline returns `"PIPELINE"` or `"MULTI"`.
pub trait PipelineExt {
    /// The OTel `db.operation.name` for this pipeline.
    ///
    /// Pass `1` for atomic (MULTI/EXEC) pipelines, any other value for non-atomic.
    fn operation(&self, count: usize) -> String;
}

impl PipelineExt for redis::Pipeline {
    fn operation(&self, count: usize) -> String {
        pipeline_operation(self, count)
    }
}

pub(crate) fn cmd_operation(cmd: &redis::Cmd) -> String {
    cmd.args_iter()
        .next()
        .and_then(|arg| {
            let redis::Arg::Simple(bytes) = arg else {
                return None;
            };
            std::str::from_utf8(bytes).ok()
        })
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "UNKNOWN".to_string())
}

pub(crate) fn pipeline_operation(pipeline: &redis::Pipeline, count: usize) -> String {
    let prefix = if count == 1 { "MULTI" } else { "PIPELINE" };
    let mut ops = pipeline.cmd_iter().map(cmd_operation);
    match ops.next() {
        None => prefix.to_string(),
        Some(first) => {
            if ops.all(|op| op == first) {
                format!("{prefix} {first}")
            } else {
                prefix.to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmd_operation_uppercases() {
        assert_eq!(redis::cmd("get").arg("k").clone().operation(), "GET");
        assert_eq!(redis::cmd("SET").arg("k").arg("v").clone().operation(), "SET");
    }

    #[test]
    fn cmd_operation_unknown_fallback() {
        assert_eq!(redis::Cmd::new().operation(), "UNKNOWN");
    }

    #[test]
    fn pipeline_homogeneous_non_atomic() {
        let pipe = redis::pipe().get("a").get("b").clone();
        assert_eq!(pipe.operation(2), "PIPELINE GET");
    }

    #[test]
    fn pipeline_homogeneous_atomic() {
        let pipe = redis::pipe().atomic().set("a", 1i64).set("b", 2i64).clone();
        assert_eq!(pipe.operation(1), "MULTI SET");
    }

    #[test]
    fn pipeline_mixed() {
        let pipe = redis::pipe().get("a").set("b", 1i64).clone();
        assert_eq!(pipe.operation(2), "PIPELINE");
    }

    #[test]
    fn pipeline_empty() {
        assert_eq!(redis::pipe().clone().operation(2), "PIPELINE");
        assert_eq!(redis::pipe().atomic().clone().operation(1), "MULTI");
    }
}
