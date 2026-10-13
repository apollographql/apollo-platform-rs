//! Reads a YAML document into the JSON value that configuration is validated against, with the
//! rules `serde_yaml` 0.9 applied, from the events `saphyr` parses.

#[allow(dead_code)]
mod scalar;
#[cfg(test)]
mod tests;
