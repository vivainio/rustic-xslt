//! XDM node handles retain document identity and can hide a fragment parser's
//! synthetic wrapper behind a real document-node view.
use roxmltree::Node;
thread_local! {
    /// Creation-order ranks of documents, keyed by address. Ordering nodes of different
    /// documents by memory address would vary between runs.
    static DOCUMENT_RANKS: std::cell::RefCell<std::collections::HashMap<usize, usize>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    static NEXT_DOCUMENT_RANK: std::cell::Cell<usize> = const { std::cell::Cell::new(1) };
}
/// Record a newly created document; a reused address gets a fresh rank.
fn register_document(document: &roxmltree::Document<'_>) {
    let address = std::ptr::from_ref(document) as usize;
    let rank = NEXT_DOCUMENT_RANK.with(|next| {
        let rank = next.get();
        next.set(rank + 1);
        rank
    });
    DOCUMENT_RANKS.with(|ranks| ranks.borrow_mut().insert(address, rank));
}
fn document_rank(document: &roxmltree::Document<'_>) -> usize {
    let address = std::ptr::from_ref(document) as usize;
    DOCUMENT_RANKS
        .with(|ranks| ranks.borrow().get(&address).copied())
        // Documents not created through `tree` or `fragment` sort after the registered ones.
        .unwrap_or(address | (1 << (usize::BITS - 1)))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct XNode<'a> {
    pub raw: Node<'a, 'a>,
    pub attribute: Option<(&'a str, Option<&'a str>)>,
    /// A namespace node: its prefix (empty for the default namespace) and URI. The node's
    /// owner element is `raw`.
    pub namespace: Option<(&'a str, &'a str)>,
    fragment: bool,
    detached_attribute: bool,
    empty_text: bool,
    boundary: Option<Node<'a, 'a>>,
    document_uri: Option<&'a str>,
}
impl<'a> XNode<'a> {
    pub fn tree(raw: Node<'a, 'a>) -> Self {
        register_document(raw.document());
        Self {
            raw,
            attribute: None,
            namespace: None,
            fragment: false,
            detached_attribute: false,
            empty_text: false,
            boundary: None,
            document_uri: None,
        }
    }
    pub fn fragment(raw: Node<'a, 'a>) -> Self {
        register_document(raw.document());
        Self {
            raw,
            attribute: None,
            namespace: None,
            fragment: true,
            detached_attribute: false,
            empty_text: false,
            boundary: None,
            document_uri: None,
        }
    }
    pub fn relative(self, raw: Node<'a, 'a>) -> Self {
        Self {
            raw,
            attribute: None,
            namespace: None,
            fragment: self.fragment,
            detached_attribute: false,
            empty_text: self.empty_text && raw == self.raw,
            boundary: self.boundary,
            document_uri: self.document_uri,
        }
    }
    pub fn with_document_uri(mut self, uri: Option<&'a str>) -> Self {
        self.document_uri = uri;
        self
    }
    pub fn document_uri(self) -> Option<&'a str> {
        self.is_document().then_some(self.document_uri).flatten()
    }
    pub fn detached(mut self) -> Self {
        self.detached_attribute = self.is_attribute() || self.is_namespace();
        self.boundary = Some(self.raw);
        self.fragment = false;
        self
    }
    // The parser cannot retain empty text nodes. A detached backing text node
    // supplies identity while this flag supplies its actual XDM string value.
    pub fn empty_text(mut self) -> Self {
        debug_assert!(self.is_text() && self.parent().is_none());
        self.empty_text = true;
        self
    }
    pub fn is_attribute(self) -> bool {
        self.attribute.is_some()
    }
    pub fn is_namespace(self) -> bool {
        self.namespace.is_some()
    }
    /// A tree node, as opposed to an attribute or namespace node, which borrow their owner's `raw`.
    fn plain(self) -> bool {
        self.attribute.is_none() && self.namespace.is_none()
    }
    /// The namespace nodes in scope on this element, including the implicit `xml` binding.
    pub fn namespace_nodes(self) -> Vec<Self> {
        if !self.is_element() {
            return vec![];
        }
        let mut nodes: Vec<Self> = vec![Self {
            namespace: Some(("xml", "http://www.w3.org/XML/1998/namespace")),
            ..self
        }];
        nodes.extend(self.raw.namespaces().filter_map(|ns| {
            // An undeclared default namespace has no node.
            let uri = ns.uri();
            (ns.name() != Some("xml") && (ns.name().is_some() || !uri.is_empty())).then_some(Self {
                namespace: Some((ns.name().unwrap_or(""), uri)),
                ..self
            })
        }));
        nodes
    }
    pub fn is_document(self) -> bool {
        self.plain()
            && if self.fragment {
                self.raw == self.raw.document().root_element()
            } else {
                self.raw.is_root()
            }
    }
    pub fn is_element(self) -> bool {
        self.plain() && !self.is_document() && self.raw.is_element()
    }
    pub fn is_text(self) -> bool {
        self.plain() && self.raw.is_text()
    }
    pub fn is_comment(self) -> bool {
        self.plain() && self.raw.is_comment()
    }
    pub fn is_pi(self) -> bool {
        self.plain() && self.raw.is_pi()
    }
    pub fn string(self) -> String {
        if self.empty_text {
            return String::new();
        }
        if let Some((_, uri)) = self.namespace {
            return uri.into();
        }
        if let Some((local, uri)) = self.attribute {
            return self
                .raw
                .attributes()
                .find(|a| a.name() == local && a.namespace() == uri)
                .map_or("", |a| a.value())
                .into();
        }
        if self.is_document() || self.is_element() {
            return self
                .raw
                .descendants()
                .filter(|n| n.is_text())
                .filter_map(|n| n.text())
                .collect();
        }
        self.raw
            .pi()
            .and_then(|pi| pi.value)
            .or_else(|| self.raw.text())
            .unwrap_or_default()
            .into()
    }
    pub fn parent(self) -> Option<Self> {
        if self.is_attribute() || self.is_namespace() {
            // Attribute and namespace nodes belong to the element held in `raw`.
            if self.detached_attribute {
                None
            } else {
                Some(self.relative(self.raw))
            }
        } else if self.is_document() || self.boundary == Some(self.raw) {
            None
        } else {
            self.raw.parent().map(|n| self.relative(n))
        }
    }
    pub fn root(self) -> Self {
        if self.detached_attribute {
            return self;
        }
        self.relative(if let Some(boundary) = self.boundary {
            boundary
        } else if self.fragment {
            self.raw.document().root_element()
        } else {
            self.raw.document().root()
        })
    }
    pub fn name(self) -> (Option<&'a str>, &'a str) {
        if let Some((prefix, _)) = self.namespace {
            (None, prefix)
        } else if let Some((local, uri)) = self.attribute {
            (uri, local)
        } else if self.is_element() {
            (
                self.raw
                    .tag_name()
                    .namespace()
                    .filter(|uri| !uri.is_empty()),
                self.raw.tag_name().name(),
            )
        } else {
            (None, self.raw.pi().map_or("", |pi| pi.target))
        }
    }
    pub fn atomic_name(self) -> Option<crate::qname::AtomicQName> {
        if let Some((prefix, _)) = self.namespace {
            return (!prefix.is_empty()).then(|| crate::qname::AtomicQName {
                uri: None,
                local: prefix.into(),
                prefix: None,
            });
        }
        if !self.is_element() && !self.is_attribute() && !self.is_pi() {
            return None;
        }
        let (uri, local) = self.name();
        let input = self.raw.document().input_text();
        let lexical = if self.is_attribute() {
            let attribute = self
                .raw
                .attributes()
                .find(|a| a.name() == local && a.namespace() == uri)
                .unwrap();
            input[attribute.range()]
                .split([' ', '\t', '\n', '\r', '='])
                .next()
                .unwrap()
        } else if self.is_element() {
            input[self.raw.range().start + 1..]
                .split([' ', '\t', '\n', '\r', '/', '>'])
                .next()
                .unwrap()
        } else {
            local
        };
        let prefix = if self.is_pi() {
            None
        } else {
            lexical.split_once(':').map(|(prefix, _)| prefix.to_owned())
        };
        Some(crate::qname::AtomicQName {
            uri: uri.map(str::to_owned),
            local: local.into(),
            prefix,
        })
    }
    pub fn children(self) -> impl DoubleEndedIterator<Item = Self> {
        self.raw
            .children()
            .filter(move |_| self.plain())
            .map(move |n| self.relative(n))
    }
    pub fn attributes(self) -> Vec<Self> {
        if !self.is_element() {
            return vec![];
        }
        self.raw
            .attributes()
            .map(|a| Self {
                raw: self.raw,
                attribute: Some((a.name(), a.namespace())),
                namespace: None,
                fragment: self.fragment,
                detached_attribute: false,
                empty_text: false,
                boundary: self.boundary,
                document_uri: self.document_uri,
            })
            .collect()
    }
    pub fn descendants(self) -> Vec<Self> {
        if !self.plain() {
            vec![self]
        } else {
            self.raw.descendants().map(|n| self.relative(n)).collect()
        }
    }
    /// Document order: an element, then its namespace nodes, then its attributes.
    pub fn order(self) -> (usize, u32, u8, &'a str, Option<&'a str>) {
        let (local, uri) = match (self.namespace, self.attribute) {
            (Some((prefix, _)), _) => (prefix, None),
            (None, attribute) => attribute.unwrap_or(("", None)),
        };
        (
            document_rank(self.raw.document()),
            self.raw.id().get(),
            if self.is_namespace() {
                1
            } else {
                2 * u8::from(self.is_attribute())
            },
            local,
            uri,
        )
    }
}
