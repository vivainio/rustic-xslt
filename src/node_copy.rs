//! `fn:copy-of` and `fn:snapshot`: parentless copies of nodes. A node is written as XML with
//! its in-scope namespaces and rebuilt as a temporary tree, so copies have new identity.
use crate::{
    Diagnostic,
    node::XNode,
    trees::Trees,
    xpath::{Item, Value},
};

fn escape(text: &str, attribute: bool, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            '"' if attribute => out.push_str("&quot;"),
            '\t' | '\n' if attribute => out.push_str(&format!("&#{};", c as u32)),
            c => out.push(c),
        }
    }
}

type Scope<'a> = Vec<(Option<&'a str>, &'a str)>;

fn scope<'a>(node: roxmltree::Node<'a, 'a>) -> Scope<'a> {
    node.namespaces().map(|n| (n.name(), n.uri())).collect()
}

/// The prefix a name needs in this element's scope; attributes cannot use the default namespace.
fn prefixed(
    node: roxmltree::Node<'_, '_>,
    uri: Option<&str>,
    local: &str,
    attribute: bool,
) -> String {
    let Some(uri) = uri else {
        return local.to_owned();
    };
    if uri == "http://www.w3.org/XML/1998/namespace" {
        return format!("xml:{local}");
    }
    let found = node
        .namespaces()
        .find(|n| n.uri() == uri && (n.name().is_some() || !attribute));
    match found.and_then(|n| n.name()) {
        Some(prefix) => format!("{prefix}:{local}"),
        None => local.to_owned(),
    }
}

fn open_element(node: XNode<'_>, parent: Option<&Scope<'_>>, out: &mut String) -> String {
    let raw = node.raw;
    let (uri, local) = (raw.tag_name().namespace(), raw.tag_name().name());
    let name = prefixed(raw, uri.filter(|u| !u.is_empty()), local, false);
    out.push('<');
    out.push_str(&name);
    for (prefix, uri) in scope(raw) {
        let inherited = parent.is_some_and(|p| p.contains(&(prefix, uri)));
        if !inherited {
            match prefix {
                Some(prefix) => out.push_str(&format!(" xmlns:{prefix}=\"")),
                None => out.push_str(" xmlns=\""),
            }
            escape(uri, true, out);
            out.push('"');
        }
    }
    for attribute in raw.attributes() {
        out.push(' ');
        out.push_str(&prefixed(
            raw,
            attribute.namespace(),
            attribute.name(),
            true,
        ));
        out.push_str("=\"");
        escape(attribute.value(), true, out);
        out.push('"');
    }
    name
}

enum Work<'a> {
    Open(XNode<'a>, Option<Scope<'a>>),
    Close(String),
}

/// Write the node and its descendants without recursion. The outermost element declares
/// every in-scope namespace; descendants declare only what differs from their parent.
pub(crate) fn write(node: XNode<'_>, out: &mut String) {
    let mut work = vec![Work::Open(node, None)];
    while let Some(next) = work.pop() {
        let (current, parent) = match next {
            Work::Close(name) => {
                out.push_str(&format!("</{name}>"));
                continue;
            }
            Work::Open(node, parent) => (node, parent),
        };
        if current.is_document() {
            work.extend(current.children().rev().map(|n| Work::Open(n, None)));
        } else if current.is_element() {
            let own = scope(current.raw);
            let name = open_element(current, parent.as_ref(), out);
            let undeclare = current.raw.tag_name().namespace().is_none_or(str::is_empty)
                && parent
                    .as_ref()
                    .is_some_and(|p| p.iter().any(|(prefix, _)| prefix.is_none()))
                && !own.iter().any(|(prefix, _)| prefix.is_none());
            if undeclare {
                out.push_str(" xmlns=\"\"");
            }
            if current.children().next().is_none() {
                out.push_str("/>");
                continue;
            }
            out.push('>');
            work.push(Work::Close(name));
            work.extend(
                current
                    .children()
                    .rev()
                    .map(|n| Work::Open(n, Some(own.clone()))),
            );
        } else if current.is_text() {
            escape(&current.string(), false, out);
        } else if current.is_comment() {
            out.push_str(&format!("<!--{}-->", current.string()));
        } else if current.is_pi() {
            let target = current.name().1;
            let value = current.string();
            if value.is_empty() {
                out.push_str(&format!("<?{target}?>"));
            } else {
                out.push_str(&format!("<?{target} {value}?>"));
            }
        }
    }
}

fn rebuild<'a>(trees: &Trees<'a>, xml: String, document: bool) -> Result<Item<'a>, Diagnostic> {
    let built = trees.construct(xml, None, "XPTY0004")?;
    let Some(Item::Node(root)) = built.into_iter().next() else {
        return Err(Diagnostic::new("XPDY0130", "copy produced no tree", "run"));
    };
    if document {
        return Ok(Item::Node(root));
    }
    root.children()
        .next()
        .map(|n| Item::Node(n.detached()))
        .ok_or_else(|| Diagnostic::new("XPDY0130", "copy produced no node", "run"))
}

/// `fn:copy-of`: each node becomes a new parentless deep copy; other items are unchanged.
pub(crate) fn copy_of<'a>(
    trees: &Trees<'a>,
    items: Value<'a>,
    charge: &mut dyn FnMut(usize) -> Result<(), Diagnostic>,
) -> Result<Value<'a>, Diagnostic> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Item::Node(node) = item else {
            out.push(item);
            continue;
        };
        if node.is_attribute() || node.is_namespace() {
            out.push(Item::Node(node.detached()));
            continue;
        }
        let mut xml = String::new();
        write(node, &mut xml);
        charge(xml.len())?;
        if xml.is_empty() && node.is_text() {
            out.push(Item::Node(node.detached()));
            continue;
        }
        out.push(rebuild(trees, xml, node.is_document())?);
    }
    Ok(out)
}

/// `fn:snapshot`: a deep copy of each node that also keeps copies of its ancestors (with their
/// attributes and namespaces, but not their other children).
pub(crate) fn snapshot<'a>(
    trees: &Trees<'a>,
    items: Value<'a>,
    charge: &mut dyn FnMut(usize) -> Result<(), Diagnostic>,
) -> Result<Value<'a>, Diagnostic> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Item::Node(node) = item else {
            out.push(item);
            continue;
        };
        let target = if node.is_attribute() {
            node.parent()
        } else {
            Some(node)
        };
        let mut chain = vec![];
        let mut cursor = target.and_then(|n| n.parent());
        while let Some(parent) = cursor {
            chain.push(parent);
            cursor = parent.parent();
        }
        chain.reverse();
        let mut xml = String::new();
        let mut closes = vec![];
        let mut parent_scope: Option<Scope<'_>> = None;
        for ancestor in chain.iter().filter(|a| a.is_element()) {
            let name = open_element(*ancestor, parent_scope.as_ref(), &mut xml);
            xml.push('>');
            parent_scope = Some(scope(ancestor.raw));
            closes.push(name);
        }
        if let Some(target) = target {
            if node.is_attribute() || node.is_namespace() {
                // The attribute's own element is the leaf; copy it shallowly.
                let name = open_element(target, parent_scope.as_ref(), &mut xml);
                xml.push_str("/>");
                let _ = name;
            } else {
                write(target, &mut xml);
            }
        }
        for name in closes.iter().rev() {
            xml.push_str(&format!("</{name}>"));
        }
        charge(xml.len())?;
        let root = rebuild(trees, xml, true)?;
        let Item::Node(mut cursor) = root else {
            unreachable!()
        };
        let depth = chain.iter().filter(|a| a.is_element()).count();
        for _ in 0..depth {
            cursor = cursor
                .children()
                .find(|n| n.is_element())
                .ok_or_else(|| Diagnostic::new("XPDY0130", "snapshot lost an ancestor", "run"))?;
        }
        if node.is_document() {
            out.push(Item::Node(cursor));
            continue;
        }
        let leaf = if node.is_namespace() {
            let prefix = node.name().1;
            cursor
                .children()
                .find(|n| n.is_element())
                .and_then(|element| {
                    element
                        .namespace_nodes()
                        .into_iter()
                        .find(|n| n.name().1 == prefix)
                })
        } else if node.is_attribute() {
            // The attribute's element is the last copied level.
            let (uri, local) = node.name();
            cursor
                .children()
                .find(|n| n.is_element())
                .and_then(|element| {
                    element
                        .attributes()
                        .into_iter()
                        .find(|a| a.name() == (uri, local))
                })
        } else {
            cursor.children().next()
        };
        let leaf =
            leaf.ok_or_else(|| Diagnostic::new("XPDY0130", "snapshot lost the node", "run"))?;
        // Without ancestors the copy is a parentless node, not a child of the wrapper.
        out.push(Item::Node(if chain.is_empty() {
            leaf.detached()
        } else {
            leaf
        }));
    }
    Ok(out)
}
