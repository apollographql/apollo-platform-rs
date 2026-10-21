//! Text-preserving insertion of entries into an existing release section

use crate::support::commit_types::ChangeType;

/// A `### <title>` category inside the release section.
struct Category<'a> {
    title: &'a str,
    /// Offset of the category's heading line.
    start: usize,
    /// Offset just past the category's last non-blank line.
    content_end: usize,
}

impl Category<'_> {
    fn order(&self) -> Option<u8> {
        ChangeType::ALL
            .iter()
            .find(|change_type| change_type.section_title() == self.title)
            .map(ChangeType::order)
    }
}

/// The `## [<version>]` section of a changelog.
struct Section<'a> {
    /// Offset of the section's heading line.
    start: usize,
    /// Offset of the next level-1 or level-2 heading, or the end of the changelog.
    end: usize,
    /// Offset just past the section's last non-blank line.
    content_end: usize,
    categories: Vec<Category<'a>>,
}

/// Inserts formatted entries into the `## [<version>]` section of `changelog`.
///
/// Each entry goes at the end of its type's `###` category. A missing category is created
/// before the first known category that sorts after it, otherwise after the last known
/// category, otherwise at the end of the section. Entries whose exact text already starts a
/// line in the section are skipped. Every other byte of `changelog` is kept as it was.
///
/// Returns `None` when `changelog` has no section for `version`.
pub(super) fn insert_entries(
    changelog: &str,
    version: &str,
    entries: &[(ChangeType, String)],
) -> Option<String> {
    let section = find_section(changelog, version)?;
    let section_text = &changelog[section.start..section.end];

    let mut insertions: Vec<(usize, String)> = Vec::new();
    for change_type in ChangeType::ALL {
        let new_entries: Vec<&str> = entries
            .iter()
            .filter(|(entry_type, entry)| {
                *entry_type == change_type && !section_text.contains(&format!("\n{entry}"))
            })
            .map(|(_, entry)| entry.as_str())
            .collect();
        if new_entries.is_empty() {
            continue;
        }
        let entries_block = new_entries.join("\n");

        let title = change_type.section_title();
        let insertion = match section.categories.iter().find(|c| c.title == title) {
            Some(category) => (category.content_end, entries_block),
            None => (
                new_category_position(&section, change_type.order()),
                format!("### {title}\n\n{entries_block}"),
            ),
        };
        insertions.push(insertion);
    }

    Some(apply_insertions(changelog, insertions))
}

fn new_category_position(section: &Section<'_>, order: u8) -> usize {
    let known = || section.categories.iter().filter(|c| c.order().is_some());
    if let Some(later) = known().find(|c| c.order() > Some(order)) {
        later.start
    } else if let Some(last) = known().next_back() {
        last.content_end
    } else {
        section.content_end
    }
}

/// Splices blocks into `text`, separating each from its neighbours with a blank line.
///
/// Blocks sharing a position are inserted in the order given.
fn apply_insertions(text: &str, mut insertions: Vec<(usize, String)>) -> String {
    insertions.sort_by_key(|(position, _)| *position);

    let mut output = String::with_capacity(text.len());
    let mut copied = 0;
    let mut pending = insertions.into_iter().peekable();
    while let Some((position, first)) = pending.next() {
        let mut blocks = vec![first];
        while let Some((_, block)) = pending.next_if(|(next, _)| *next == position) {
            blocks.push(block);
        }

        output.push_str(&text[copied..position]);
        let (before, after) = text.split_at(position);
        output.push_str(if before.is_empty() || before.ends_with("\n\n") {
            ""
        } else if before.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        });
        output.push_str(&blocks.join("\n"));
        if !(after.is_empty() || after.starts_with(['\n', '\r'])) {
            output.push('\n');
        }
        copied = position;
    }
    output.push_str(&text[copied..]);
    output
}

fn find_section<'a>(changelog: &'a str, version: &str) -> Option<Section<'a>> {
    let version_heading = format!("## [{version}]");
    let mut section: Option<Section<'a>> = None;
    let mut open_fence: Option<(char, usize)> = None;
    let mut offset = 0;

    for line in changelog.split_inclusive('\n') {
        let start = offset;
        let end = start + line.len();
        offset = end;

        let level = match open_fence {
            Some(open) => {
                if fence(line).is_some_and(|close| closes(open, close, line)) {
                    open_fence = None;
                }
                None
            }
            None => {
                open_fence = fence(line);
                heading_level(line)
            }
        };

        match (&mut section, level) {
            (None, Some(2)) if line.starts_with(&version_heading) => {
                section = Some(Section {
                    start,
                    end: changelog.len(),
                    content_end: end,
                    categories: Vec::new(),
                });
            }
            (None, _) => {}
            (Some(current), Some(level)) if level <= 2 => {
                current.end = start;
                break;
            }
            (Some(current), level) => {
                if level == Some(3) {
                    current.categories.push(Category {
                        title: line[3..].trim(),
                        start,
                        content_end: end,
                    });
                }
                if !line.trim().is_empty() {
                    current.content_end = end;
                    if let Some(category) = current.categories.last_mut() {
                        category.content_end = end;
                    }
                }
            }
        }
    }

    section
}

/// The level of an ATX heading line such as `### Features`.
fn heading_level(line: &str) -> Option<usize> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    let rest = &line[level..];
    ((1..=6).contains(&level) && (rest.trim().is_empty() || rest.starts_with([' ', '\t'])))
        .then_some(level)
}

/// The marker character and length of a code fence line such as ```` ```rust ````.
fn fence(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start_matches(' ');
    if line.len() - trimmed.len() > 3 {
        return None;
    }
    let marker = trimmed.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let length = trimmed.chars().take_while(|c| *c == marker).count();
    (length >= 3).then_some((marker, length))
}

fn closes(
    (open_marker, open_length): (char, usize),
    (marker, length): (char, usize),
    line: &str,
) -> bool {
    marker == open_marker
        && length >= open_length
        && line.trim_start_matches(' ')[length..].trim().is_empty()
}
