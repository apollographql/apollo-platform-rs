//! Markdown checks shared by changesets and CHANGELOG.md release sections
//!
//! These catch Markdown that renders on its own but breaks the changelog it is copied into,
//! such as a code block that never closes and turns the rest of the file into code.

use markdown::ParseOptions;
use markdown::mdast::{Code, Node};
use std::fmt;

const PREVIEW_HINT: &str = "Run `just changeset-preview <crate>` to see how it renders.";

/// The deepest heading level CHANGELOG.md uses for its own structure: each entry is a `####`
const MAX_CHANGELOG_HEADING_DEPTH: u8 = 4;

/// A problem found in a piece of Markdown, located by its 1-based line
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MarkdownProblem {
    pub line: usize,
    pub message: String,
}

impl MarkdownProblem {
    /// The same problem with its line moved down by `lines`, for Markdown taken from a larger file
    pub(crate) fn offset_by(self, lines: usize) -> Self {
        Self {
            line: self.line + lines,
            ..self
        }
    }
}

impl fmt::Display for MarkdownProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Line {}: {}", self.line, self.message)
    }
}

/// Find code blocks that are never closed and Mermaid diagrams
pub(crate) fn check_code_blocks(markdown: &str) -> Vec<MarkdownProblem> {
    let Some(root) = parse(markdown) else {
        return Vec::new();
    };
    let mut blocks = Vec::new();
    collect_code_blocks(&root, &mut blocks);

    let mut problems = Vec::new();
    for code in blocks {
        let Some(position) = &code.position else {
            continue;
        };
        let line = position.start.line;
        let source = &markdown[position.start.offset..position.end.offset];
        if let Some(fence) = unclosed_fence(code, source) {
            problems.push(MarkdownProblem {
                line,
                message: format!(
                    "the code block opened with `` {fence} `` is never closed, so everything after \
                     it in CHANGELOG.md would render as code. Add a closing `` {fence} `` line \
                     after the code."
                ),
            });
        }
        if code
            .lang
            .as_deref()
            .is_some_and(|lang| lang.eq_ignore_ascii_case("mermaid"))
        {
            problems.push(MarkdownProblem {
                line,
                message: "remove this Mermaid diagram. Diagrams don't belong in changelogs: \
                          describe the change in words, or link to documentation that shows it."
                    .to_string(),
            });
        }
    }
    problems
}

/// Find headings of levels 1 to 4 at any depth
///
/// CHANGELOG.md uses those levels for its title, releases, change types and entries, so a
/// changeset body may only use `#####` and `######`.
pub(crate) fn check_headings(markdown: &str) -> Vec<MarkdownProblem> {
    let Some(root) = parse(markdown) else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    collect_headings(&root, markdown, &mut problems);
    problems
}

fn collect_headings(node: &Node, markdown: &str, problems: &mut Vec<MarkdownProblem>) {
    if let Node::Heading(heading) = node
        && heading.depth <= MAX_CHANGELOG_HEADING_DEPTH
        && let Some(position) = &heading.position
    {
        // A setext heading's source ends with its underline; quote only the text
        let quoted = markdown[position.start.offset..position.end.offset]
            .lines()
            .next()
            .unwrap_or_default()
            .trim();
        problems.push(MarkdownProblem {
            line: position.start.line,
            message: format!(
                "the heading `` {quoted} `` would break the changelog, which uses heading levels \
                 1 to 4 for releases, change types and entries. Use `#####` or **bold text** \
                 instead."
            ),
        });
    }
    for child in node.children().into_iter().flatten() {
        collect_headings(child, markdown, problems);
    }
}

/// Check that `body` keeps its structure where it appears in `rendered`, starting at byte
/// `body_start`
///
/// Returns the first top-level block of `body` that changes, located by its line in `body`.
pub(crate) fn check_in_context(
    body: &str,
    rendered: &str,
    body_start: usize,
) -> Option<MarkdownProblem> {
    let alone = parse(body)?;
    let in_context = parse(rendered)?;
    let body_end = body_start + body.len();
    let placed: Vec<&Node> = top_level(&in_context)
        .iter()
        .filter(|node| {
            node.position()
                .is_some_and(|p| (body_start..body_end).contains(&p.start.offset))
        })
        .collect();

    for (index, block) in top_level(&alone).iter().enumerate() {
        let line = block.position().map_or(1, |p| p.start.line);
        let kind = describe(block);
        let Some(placed) = placed.get(index) else {
            return Some(MarkdownProblem {
                line,
                message: format!(
                    "the {kind} here merges into the block before it once written into \
                     CHANGELOG.md. {PREVIEW_HINT}"
                ),
            });
        };
        let absorbs_what_follows = placed.position().is_some_and(|p| {
            p.end.offset > body_end && !rendered[body_end..p.end.offset].trim().is_empty()
        });
        if absorbs_what_follows {
            return Some(MarkdownProblem {
                line,
                message: format!(
                    "the {kind} that starts here doesn't end with the changeset, so in \
                     CHANGELOG.md it would swallow the entries that follow. Close it before the \
                     end of the changeset."
                ),
            });
        }
        if shape(placed) != shape(block) {
            let placed_kind = describe(placed);
            let change = if placed_kind == kind {
                format!("the {kind} here is laid out differently")
            } else {
                format!("the {kind} here is no longer a {kind} (it becomes a {placed_kind})")
            };
            return Some(MarkdownProblem {
                line,
                message: format!("{change} once written into CHANGELOG.md. {PREVIEW_HINT}"),
            });
        }
    }
    None
}

/// GitHub Flavored Markdown, which is how GitHub shows CHANGELOG.md and release notes
fn parse(markdown: &str) -> Option<Node> {
    markdown::to_mdast(markdown, &ParseOptions::gfm()).ok()
}

fn top_level(root: &Node) -> &[Node] {
    root.children().map_or(&[], Vec::as_slice)
}

fn collect_code_blocks<'a>(node: &'a Node, blocks: &mut Vec<&'a Code>) {
    if let Node::Code(code) = node {
        blocks.push(code);
    }
    for child in node.children().into_iter().flatten() {
        collect_code_blocks(child, blocks);
    }
}

/// The opening fence of a fenced code block when no closing fence follows it
fn unclosed_fence<'a>(code: &Code, source: &'a str) -> Option<&'a str> {
    let mut lines = source.lines().map(strip_container_prefix);
    let opening = lines.next()?;
    // An indented code block keeps its first line in its value; a fenced one doesn't
    if code.value.lines().next() == Some(opening) {
        return None;
    }
    let marker = opening.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let fence_len = opening.chars().take_while(|&c| c == marker).count();
    if fence_len < 3 {
        return None;
    }
    let fence = &opening[..fence_len];
    let closed = lines.next_back().is_some_and(|last| {
        let last = last.trim_end();
        last.len() >= fence_len && last.chars().all(|c| c == marker)
    });
    (!closed).then_some(fence)
}

/// A line without the indentation and `>` markers of the list items and quotes around it
fn strip_container_prefix(line: &str) -> &str {
    line.trim_start_matches(|c: char| c == '>' || c.is_whitespace())
}

/// The kinds of a node and its descendants, ignoring their text
#[derive(PartialEq, Eq)]
struct Shape {
    kind: &'static str,
    children: Vec<Shape>,
}

fn shape(node: &Node) -> Shape {
    Shape {
        kind: describe(node),
        children: node.children().into_iter().flatten().map(shape).collect(),
    }
}

/// What a PR author would call this node
fn describe(node: &Node) -> &'static str {
    match node {
        Node::Code(_) => "code block",
        Node::Html(_) => "HTML block",
        Node::List(list) if list.ordered => "numbered list",
        Node::List(_) => "list",
        Node::ListItem(_) => "list item",
        Node::Paragraph(_) => "paragraph",
        Node::Heading(_) => "heading",
        Node::Blockquote(_) => "quote",
        Node::Table(_) => "table",
        Node::TableRow(_) => "table row",
        Node::TableCell(_) => "table cell",
        Node::ThematicBreak(_) => "horizontal rule",
        Node::Definition(_) => "link definition",
        Node::FootnoteDefinition(_) => "footnote",
        Node::Link(_) | Node::LinkReference(_) => "link",
        Node::Image(_) | Node::ImageReference(_) => "image",
        Node::InlineCode(_) => "inline code",
        Node::Emphasis(_) => "emphasis",
        Node::Strong(_) => "bold text",
        Node::Delete(_) => "strikethrough",
        Node::Break(_) => "line break",
        Node::Text(_) => "text",
        _ => "Markdown element",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use indoc::indoc;

    #[test]
    fn unclosed_fence_is_reported_at_its_opening_line() {
        let markdown = indoc! {"
            Some text.

            ```rust
            let x = 1;
        "};

        let problems = check_code_blocks(markdown);

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].line, 3);
        assert!(problems[0].message.contains("never closed"));
    }

    #[test]
    fn unclosed_fence_in_list_item_is_reported() {
        let markdown = indoc! {"
            - Before:

              ```rust
              let x = 1;

            Not indented, so the list item and its code block end here.
        "};

        let problems = check_code_blocks(markdown);

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].line, 3);
    }

    #[test]
    fn closed_fences_pass_including_longer_and_tilde_fences() {
        let markdown = indoc! {"
            ````md
            ```rust
            nested
            ```
            ````

            ~~~
            tilde
            ~~~

            > ```
            > quoted
            > ```

                ```
                an indented code block showing a fence
        "};

        assert_eq!(check_code_blocks(markdown), vec![]);
    }

    #[test]
    fn mermaid_block_is_rejected() {
        let markdown = indoc! {"
            How it works:

            ```mermaid
            flowchart LR
                A --> B
            ```
        "};

        let problems = check_code_blocks(markdown);

        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].line, 3);
        assert!(problems[0].message.contains("Mermaid"));
    }

    #[test]
    fn body_that_swallows_what_follows_is_reported() {
        let body = indoc! {"
            Some text.

            <!-- a comment that is never closed
        "};
        let rendered = format!("#### entry\n\n{body}\n#### next entry\n");

        let problem = check_in_context(body, &rendered, rendered.find(body).unwrap()).unwrap();

        assert_eq!(problem.line, 3);
        assert!(problem.message.contains("swallow"), "{problem}");
    }

    #[test]
    fn body_that_is_parsed_differently_is_reported() {
        let body = "    indented code";
        // A list item before the body would absorb the indented code as a paragraph
        let rendered = format!("- item\n\n{body}\n");

        let problem = check_in_context(body, &rendered, rendered.find(body).unwrap()).unwrap();

        assert_eq!(problem.line, 1);
        assert!(problem.message.contains("code block"), "{problem}");
    }

    #[test]
    fn body_that_keeps_its_structure_passes() {
        let body = indoc! {"
            | a | b |
            |---|---|
            | 1 | 2 |

            1. first
               - nested
            2. [second](https://example.com)
        "};
        let rendered = format!("#### entry\n\n{body}\n#### next entry\n");

        assert_eq!(
            check_in_context(body, &rendered, rendered.find(body).unwrap()),
            None
        );
    }
}
