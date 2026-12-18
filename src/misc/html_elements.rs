//! A small HTML element tree parser for the elements panel.
//!
//! It is not a full HTML parser: it tracks tags, nesting, void elements,
//! comments and raw-text elements well enough to show a document outline.

/// One element in the document tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    /// The lowercase tag name (`div`, `p`, …); `#document` for the root.
    pub tag: String,
    pub children: Vec<Element>,
    /// Byte range of the element in the source, from its opening `<tag>` to
    /// the end of its closing tag (or the end of the source when unclosed).
    pub span: std::ops::Range<usize>,
}

impl Default for Element {
    fn default() -> Self {
        Self {
            tag: String::new(),
            children: Vec::new(),
            span: 0..0,
        }
    }
}

/// Tags that never have children or a closing tag.
const VOID_TAGS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// Tags whose content is raw text and may contain `<`.
const RAW_TEXT_TAGS: &[&str] = &["script", "style"];

/// How deep the element tree may nest, including the document root.
///
/// The tree is walked recursively when drawing, filtering, and dropping it,
/// so a pathological document must not be able to nest without bound.
const MAX_ELEMENT_DEPTH: usize = 128;

/// Parse `html` into a tree of elements rooted at `#document`.
pub fn parse(html: &str) -> Element {
    let root = Element {
        tag: "#document".to_owned(),
        children: Vec::new(),
        span: 0..html.len(),
    };
    let mut stack: Vec<Element> = vec![root];
    let mut rest = html;

    while let Some(open) = rest.find('<') {
        let start = html.len() - rest.len() + open;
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
            let close_end = html.len() - rest.len();
            close_tag(&mut stack, &tag, close_end);
            continue;
        }

        // An opening tag.
        let Some(end) = tag_end(rest) else {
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
        let open_end = html.len() - rest.len();

        if tag.is_empty() {
            continue;
        }

        let element = Element {
            tag: tag.clone(),
            children: Vec::new(),
            span: start..open_end,
        };
        if VOID_TAGS.contains(&tag.as_str()) || self_closing {
            stack
                .last_mut()
                .expect("the document root is never popped")
                .children
                .push(element);
        } else if RAW_TEXT_TAGS.contains(&tag.as_str()) {
            if stack.len() < MAX_ELEMENT_DEPTH {
                stack.push(element);
            }
            // Jump over the raw content to the matching closing tag, whether
            // or not the element itself fit in the tree.
            let close = format!("</{tag}");
            match rest.to_ascii_lowercase().find(&close) {
                Some(position) => rest = &rest[position..],
                None => rest = "",
            }
        } else if stack.len() < MAX_ELEMENT_DEPTH {
            stack.push(element);
        }
        // Past the depth cap the element is dropped: the outline is
        // meaningless that deep, and the tree must stay safe to walk.
    }

    // Attach anything that was never closed.
    while stack.len() > 1 {
        let mut element = stack.pop().expect("the document root is never popped");
        element.span.end = html.len();
        stack
            .last_mut()
            .expect("the document root is never popped")
            .children
            .push(element);
    }

    stack.pop().expect("the document root is never popped")
}

/// The index of the `>` that ends a tag, ignoring `>` inside quoted
/// attribute values (`<div title="a>b">`).
fn tag_end(text: &str) -> Option<usize> {
    let mut quote = None;
    for (index, character) in text.char_indices() {
        match (quote, character) {
            (Some(open), character) if character == open => quote = None,
            (None, '"' | '\'') => quote = Some(character),
            (None, '>') => return Some(index),
            _ => {}
        }
    }
    // Unbalanced quotes: fall back to the first `>`, like a lenient parser.
    text.find('>')
}

/// Close the innermost `tag`, attaching any unclosed children to it first.
///
/// `close_end` is the byte offset just past the closing tag; it becomes the
/// end of every span closed here.
fn close_tag(stack: &mut Vec<Element>, tag: &str, close_end: usize) {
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
        let mut element = stack.pop().expect("the document root is never popped");
        element.span.end = close_end;
        stack
            .last_mut()
            .expect("the document root is never popped")
            .children
            .push(element);
    }
    let mut element = stack.pop().expect("the document root is never popped");
    element.span.end = close_end;
    stack
        .last_mut()
        .expect("the document root is never popped")
        .children
        .push(element);
}

/// The deepest element whose span contains `byte`.
pub fn deepest(element: &Element, byte: usize) -> Option<&Element> {
    if !element.span.contains(&byte) {
        return None;
    }
    let mut found = element;
    for child in &element.children {
        if let Some(inner) = deepest(child, byte) {
            found = inner;
            break;
        }
    }
    Some(found)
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

    #[test]
    fn handles_malformed_markup_without_panicking() {
        let tree = parse("<div><span></div></span><");
        assert_eq!(tags(&tree), ["div"]);
        assert_eq!(tags(&tree.children[0]), ["span"]);

        let empty_tag = parse("<>");
        assert_eq!(empty_tag.tag, "#document");
        assert!(empty_tag.children.is_empty());
    }

    #[test]
    fn tracks_element_spans() {
        let html = "<div><p>x</p></div>";
        let tree = parse(html);
        let div = &tree.children[0];
        assert_eq!(div.span, 0..html.len());
        let p = &div.children[0];
        assert_eq!(&html[p.span.clone()], "<p>x</p>");
    }

    #[test]
    fn finds_the_deepest_element_at_a_byte() {
        let html = "<div><p>x</p></div>";
        let tree = parse(html);
        assert_eq!(deepest(&tree, 0).map(|e| e.tag.as_str()), Some("div"));
        assert_eq!(deepest(&tree, 6).map(|e| e.tag.as_str()), Some("p"));
        assert_eq!(deepest(&tree, html.len()), None);
    }

    #[test]
    fn ignores_angle_brackets_inside_attribute_values() {
        let html = r#"<div title="a>b"><p>x</p></div>"#;
        let tree = parse(html);
        assert_eq!(tags(&tree), ["div"]);
        assert_eq!(tags(&tree.children[0]), ["p"]);
        assert_eq!(tree.children[0].span, 0..html.len());
    }

    #[test]
    fn tolerates_unbalanced_quotes() {
        let tree = parse("<div class=\"x>text <p>y</p>");
        assert_eq!(tags(&tree), ["div"]);
        assert_eq!(tags(&tree.children[0]), ["p"]);
    }

    #[test]
    fn caps_pathological_nesting() {
        let html = "<div>".repeat(10_000);
        let tree = parse(&html);

        fn depth(element: &Element) -> usize {
            1 + element.children.iter().map(depth).max().unwrap_or(0)
        }
        assert!(depth(&tree) <= MAX_ELEMENT_DEPTH);
        // Dropping the tree is recursive too; it must not overflow either.
        drop(tree);
    }
}
