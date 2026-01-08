//! Markdown AST utilities for changelog parsing

use markdown::mdast::Node;

/// Extract plain text from a heading node
pub fn extract_heading_text(node: &Node) -> String {
    match node {
        Node::Heading(h) => h
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// Extract plain text from any node
pub fn extract_text(node: &Node) -> String {
    match node {
        Node::Text(t) => t.value.clone(),
        Node::InlineCode(c) => format!("`{}`", c.value),
        Node::Strong(s) => s
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        Node::Emphasis(e) => e
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        Node::Link(l) => l
            .children
            .iter()
            .map(extract_text)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// Extract list items as formatted strings
pub fn extract_list_items(node: &Node, entries: &mut Vec<String>) {
    if let Node::List(list) = node {
        for item in &list.children {
            if let Node::ListItem(_) = item {
                let text = node_to_markdown(item);
                // The node_to_markdown for ListItem includes the "- " prefix
                entries.push(text.trim().to_string());
            }
        }
    }
}

/// Convert a node back to markdown text
pub fn node_to_markdown(node: &Node) -> String {
    match node {
        Node::Heading(h) => {
            let prefix = "#".repeat(h.depth as usize);
            let text: String = h.children.iter().map(node_to_markdown).collect();
            format!("{} {}\n", prefix, text)
        }
        Node::Paragraph(p) => {
            let text: String = p.children.iter().map(node_to_markdown).collect();
            format!("{}\n", text)
        }
        Node::Text(t) => t.value.clone(),
        Node::Strong(s) => {
            let inner: String = s.children.iter().map(node_to_markdown).collect();
            format!("**{}**", inner)
        }
        Node::Emphasis(e) => {
            let inner: String = e.children.iter().map(node_to_markdown).collect();
            format!("*{}*", inner)
        }
        Node::InlineCode(c) => format!("`{}`", c.value),
        Node::Code(c) => {
            let lang = c.lang.as_deref().unwrap_or("");
            format!("```{}\n{}\n```\n", lang, c.value)
        }
        Node::Link(l) => {
            let text: String = l.children.iter().map(node_to_markdown).collect();
            format!("[{}]({})", text, l.url)
        }
        Node::List(list) => {
            let items: Vec<String> = list.children.iter().map(node_to_markdown).collect();
            items.join("")
        }
        Node::ListItem(li) => {
            let content: String = li.children.iter().map(node_to_markdown).collect();
            format!("- {}", content.trim())
        }
        Node::Break(_) => "\n".to_string(),
        _ => String::new(),
    }
}
