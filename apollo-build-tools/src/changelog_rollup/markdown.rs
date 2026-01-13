//! Markdown AST utilities for changelog parsing

use markdown::mdast::Node;

/// Extract plain text from a heading node
pub(super) fn extract_heading_text(node: &Node) -> String {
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
pub(super) fn extract_text(node: &Node) -> String {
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
pub(super) fn extract_list_items(node: &Node, entries: &mut Vec<String>) {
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
pub(super) fn node_to_markdown(node: &Node) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<Node> {
        markdown::to_mdast(text, &markdown::ParseOptions::default()).ok()
    }

    fn get_first_child(node: &Node) -> Option<&Node> {
        match node {
            Node::Root(r) => r.children.first(),
            _ => None,
        }
    }

    #[test]
    fn test_parse_returns_root() {
        let ast = parse("# Hello").unwrap();
        assert!(matches!(ast, Node::Root(_)));
    }

    #[test]
    fn test_extract_heading_text_simple() {
        let ast = parse("# Hello World").unwrap();
        let heading = get_first_child(&ast).unwrap();
        assert_eq!(extract_heading_text(heading), "Hello World");
    }

    #[test]
    fn test_extract_heading_text_with_code() {
        let ast = parse("## Use `code` here").unwrap();
        let heading = get_first_child(&ast).unwrap();
        assert_eq!(extract_heading_text(heading), "Use `code` here");
    }

    #[test]
    fn test_extract_heading_text_non_heading() {
        let ast = parse("Just a paragraph").unwrap();
        let para = get_first_child(&ast).unwrap();
        assert_eq!(extract_heading_text(para), "");
    }

    #[test]
    fn test_extract_text_plain() {
        let ast = parse("Hello").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let text_node = p.children.first().unwrap();
            assert_eq!(extract_text(text_node), "Hello");
        }
    }

    #[test]
    fn test_extract_text_inline_code() {
        let ast = parse("`code`").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let code_node = p.children.first().unwrap();
            assert_eq!(extract_text(code_node), "`code`");
        }
    }

    #[test]
    fn test_extract_text_strong() {
        let ast = parse("**bold**").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let strong_node = p.children.first().unwrap();
            assert_eq!(extract_text(strong_node), "bold");
        }
    }

    #[test]
    fn test_extract_text_emphasis() {
        let ast = parse("*italic*").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let em_node = p.children.first().unwrap();
            assert_eq!(extract_text(em_node), "italic");
        }
    }

    #[test]
    fn test_extract_text_link() {
        let ast = parse("[text](url)").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let link_node = p.children.first().unwrap();
            assert_eq!(extract_text(link_node), "text");
        }
    }

    #[test]
    fn test_extract_list_items() {
        let ast = parse("- Item 1\n- Item 2").unwrap();
        let list = get_first_child(&ast).unwrap();
        let mut items = Vec::new();
        extract_list_items(list, &mut items);
        assert_eq!(items.len(), 2);
        assert!(items[0].contains("Item 1"));
        assert!(items[1].contains("Item 2"));
    }

    #[test]
    fn test_extract_list_items_non_list() {
        let ast = parse("Not a list").unwrap();
        let para = get_first_child(&ast).unwrap();
        let mut items = Vec::new();
        extract_list_items(para, &mut items);
        assert!(items.is_empty());
    }

    #[test]
    fn test_node_to_markdown_heading() {
        let ast = parse("# Title").unwrap();
        let heading = get_first_child(&ast).unwrap();
        let md = node_to_markdown(heading);
        assert_eq!(md.trim(), "# Title");
    }

    #[test]
    fn test_node_to_markdown_paragraph() {
        let ast = parse("Hello world").unwrap();
        let para = get_first_child(&ast).unwrap();
        let md = node_to_markdown(para);
        assert_eq!(md.trim(), "Hello world");
    }

    #[test]
    fn test_node_to_markdown_strong() {
        let ast = parse("**bold**").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let strong = p.children.first().unwrap();
            assert_eq!(node_to_markdown(strong), "**bold**");
        }
    }

    #[test]
    fn test_node_to_markdown_emphasis() {
        let ast = parse("*italic*").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let em = p.children.first().unwrap();
            assert_eq!(node_to_markdown(em), "*italic*");
        }
    }

    #[test]
    fn test_node_to_markdown_inline_code() {
        let ast = parse("`code`").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let code = p.children.first().unwrap();
            assert_eq!(node_to_markdown(code), "`code`");
        }
    }

    #[test]
    fn test_node_to_markdown_link() {
        let ast = parse("[text](https://example.com)").unwrap();
        let para = get_first_child(&ast).unwrap();
        if let Node::Paragraph(p) = para {
            let link = p.children.first().unwrap();
            assert_eq!(node_to_markdown(link), "[text](https://example.com)");
        }
    }

    #[test]
    fn test_node_to_markdown_code_block() {
        let ast = parse("```rust\nlet x = 1;\n```").unwrap();
        let code = get_first_child(&ast).unwrap();
        let md = node_to_markdown(code);
        assert!(md.contains("```rust"));
        assert!(md.contains("let x = 1;"));
    }

    #[test]
    fn test_node_to_markdown_list() {
        let ast = parse("- A\n- B").unwrap();
        let list = get_first_child(&ast).unwrap();
        let md = node_to_markdown(list);
        assert!(md.contains("- A"));
        assert!(md.contains("- B"));
    }
}
