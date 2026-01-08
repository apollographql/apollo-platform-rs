//! File-based changelog rollup system
//!
//! This module handles collecting changeset entries from individual markdown files
//! in each crate's `changesets/` directory and rolling them up into a single
//! CHANGELOG.md at release time.

mod collector;
mod entry;
mod markdown;
mod rollup;

#[cfg(test)]
mod tests;

pub(crate) use collector::ChangelogCollector;
pub(crate) use rollup::ChangelogRollup;
