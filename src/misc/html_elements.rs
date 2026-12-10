//! A small HTML element tree parser for the elements panel.
//!
//! It is not a full HTML parser: it tracks tags, nesting, void elements,
//! comments and raw-text elements well enough to show a document outline.

/// One element in the document tree.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Element {
    /// The lowercase tag name (`div`, `p`, …); `#document` for the root.
    pub tag: String,
    pub children: Vec<Element>,
}

/// Tags that never have children or a closing tag.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Tags whose content is raw text and may contain `<`.
const RAW_TEXT_TAGS: &[&str] = &["script", "style"];

/// Parse `html` into a tree of elements rooted at `#document`.
pub fn parse(html: &str) -> Element {
    let root = Element {
        tag: "#document".to_owned(),
        children: Vec::new(),
    };
    let mut stack: Vec<Element> = vec![root];
    let mut rest = html;

    while let Some(open) = rest.find('<') {
        rest = &rest[open..];

        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(end) => rest = &rest[end + 3..],
                None => break,
            }
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            match rest.find('>') {
                Some(end) => rest = &rest[end + 1..],
                None => break,
            }
            continue;
        }
        if let Some(closing) = rest.strip_prefix("</") {
            let Some(end) = closing.find('>') else {
                break;
            };
            let tag = closing[..end].trim().to_ascii_lowercase();
            rest = &closing[end + 1..];
            close_tag(&mut stack, &tag);
            continue;
        }

        // An opening tag.
        let Some(end) = rest.find('>') else {
            break;
        };
        let inner = &rest[1..end];
        let self_closing = inner.trim_end().ends_with('/');
        let tag = inner
            .trim_end_matches('/')
            .trim()
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        rest = &rest[end + 1..];

        if tag.is_empty() {
            continue;
        }

        let element = Element {
            tag: tag.clone(),
            children: Vec::new(),
        };
        if VOID_TAGS.contains(&tag.as_str()) || self_closing {
            stack.last_mut().expect("root").children.push(element);
        } else if RAW_TEXT_TAGS.contains(&tag.as_str()) {
            stack.last_mut().expect("root").children.push(element);
            // Jump over the raw content to the matching closing tag.
            let close = format!("</{tag}");
            match rest.to_ascii_lowercase().find(&close) {
                Some(position) => rest = &rest[position..],
                None => rest = "",
            }
        } else {
            stack.push(element);
        }
    }

    // Attach anything that was never closed.
    while stack.len() > 1 {
        let element = stack.pop().expect("stack has a root");
        stack.last_mut().expect("root").children.push(element);
    }

    stack.pop().expect("root")
}

/// Close the innermost `tag`, attaching any unclosed children to it first.
fn close_tag(stack: &mut Vec<Element>, tag: &str) {
    // The root (`#document`, index 0) is never closed.
    let Some(index) = stack
        .iter()
        .rposition(|element| element.tag == tag && element.tag != "#document")
    else {
        return;
    };
    if index == 0 {
        return;
    }

    while stack.len() > index + 1 {
        let element = stack.pop().expect("stack has a root");
        stack.last_mut().expect("root").children.push(element);
    }
    let element = stack.pop().expect("stack has a root");
    stack.last_mut().expect("root").children.push(element);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(element: &Element) -> Vec<&str> {
        element
            .children
            .iter()
            .map(|child| child.tag.as_str())
            .collect()
    }

    #[test]
    fn parses_nested_elements() {
        let tree = parse("<html><body><h1>Hi</h1><p class=\"x\">text</p></body></html>");
        assert_eq!(tree.tag, "#document");
        assert_eq!(tags(&tree), ["html"]);

        let html = &tree.children[0];
        assert_eq!(tags(html), ["body"]);

        let body = &html.children[0];
        assert_eq!(tags(body), ["h1", "p"]);
    }

    #[test]
    fn handles_void_elements_and_comments() {
        let tree = parse("<!-- note --><div><br><img src=\"x\"></div>");
        assert_eq!(tags(&tree), ["div"]);
        assert_eq!(tags(&tree.children[0]), ["br", "img"]);
    }

    #[test]
    fn attaches_unclosed_elements() {
        let tree = parse("<div><span>text");
        let div = &tree.children[0];
        assert_eq!(div.tag, "div");
        assert_eq!(tags(div), ["span"]);
    }

    #[test]
    fn ignores_stray_closing_tags() {
        let tree = parse("</div><p>x</p>");
        assert_eq!(tags(&tree), ["p"]);
    }

    #[test]
    fn skips_raw_text_content() {
        let tree = parse("<script>if (a < b) { go(); }</script><p>x</p>");
        assert_eq!(tags(&tree), ["script", "p"]);
    }

    #[test]
    fn handles_self_closing_tags() {
        let tree = parse("<div/><span/>");
        assert_eq!(tags(&tree), ["div", "span"]);
    }
}
