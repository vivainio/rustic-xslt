//! Per-transformation arenas own temporary XML strings and parsed documents.
//! Documents are dropped before their source strings; no leaks or unsafe code.
use crate::{
    Diagnostic, Stylesheet,
    node::XNode,
    seqtype::SequenceType,
    xpath::{Item, Value},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use typed_arena::Arena;
#[derive(Clone)]
pub(crate) struct Trees<'a> {
    pub sources: &'a Arena<String>,
    pub documents: &'a Arena<roxmltree::Document<'a>>,
    max: usize,
    used: Rc<Cell<usize>>,
    /// Base URI for the next constructed tree, taken by `construct`.
    base: Rc<RefCell<Option<String>>>,
}
/// The `xml:base` attribute text for a temporary tree's wrapper element. Out of line to keep the
/// frame of the recursive `construct` small.
#[inline(never)]
fn base_attribute(base: Option<String>) -> String {
    base.map_or(String::new(), |base| {
        let escaped = base
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;");
        format!(" xml:base=\"{escaped}\"")
    })
}
impl<'a> Trees<'a> {
    /// Trees backed by leaked arenas, for static (compile-time) evaluation where no
    /// transformation arenas exist. Each call leaks a small, bounded amount of memory.
    pub fn leaked(max: usize) -> Trees<'a> {
        let sources: &'a Arena<String> = Box::leak(Box::new(Arena::new()));
        let documents: &'a Arena<roxmltree::Document<'a>> = Box::leak(Box::new(Arena::new()));
        Trees::new(sources, documents, max)
    }
    /// Parse a document without applying stylesheet whitespace rules.
    pub fn load_unprepared(&self, xml: String) -> Result<Value<'a>, Diagnostic> {
        if xml.len() > self.max.saturating_sub(self.used.get()) {
            return Err(Diagnostic::new(
                "XPDY0130",
                "temporary-tree source-byte limit exceeded",
                "run",
            ));
        }
        self.used.set(self.used.get() + xml.len());
        let text: &'a str = self.sources.alloc(xml).as_str();
        let doc: &'a roxmltree::Document<'a> = self.documents.alloc(crate::parse(text, "run")?);
        Ok(vec![Item::Node(XNode::tree(doc.root()))])
    }
    pub fn load_document(
        &self,
        xml: String,
        uri: Option<&'a str>,
        sheet: &Stylesheet,
    ) -> Result<Value<'a>, Diagnostic> {
        if xml.len() > self.max.saturating_sub(self.used.get()) {
            return Err(Diagnostic::new(
                "XPDY0130",
                "temporary-tree source-byte limit exceeded",
                "run",
            ));
        }
        self.used.set(self.used.get() + xml.len());
        let xml = crate::whitespace::prepare(sheet, &xml, false)?.unwrap_or(xml);
        let text: &'a str = self.sources.alloc(xml).as_str();
        let doc: &'a roxmltree::Document<'a> = self.documents.alloc(crate::parse(text, "run")?);
        Ok(vec![Item::Node(
            XNode::tree(doc.root()).with_document_uri(uri),
        )])
    }
    pub fn load_resolved_document(
        &self,
        xml: String,
        uri: String,
        sheet: &Stylesheet,
    ) -> Result<Value<'a>, Diagnostic> {
        let absolute = crate::uri_resolution::resolve(&uri, None).is_ok();
        let uri = if absolute {
            if uri.len() > self.max.saturating_sub(self.used.get()) {
                return Err(Diagnostic::new(
                    "XPDY0130",
                    "temporary-tree source-byte limit exceeded",
                    "run",
                ));
            }
            self.used.set(self.used.get() + uri.len());
            Some(self.sources.alloc(uri).as_str() as &'a str)
        } else {
            None
        };
        self.load_document(xml, uri, sheet)
    }
    pub fn new(
        sources: &'a Arena<String>,
        documents: &'a Arena<roxmltree::Document<'a>>,
        max: usize,
    ) -> Self {
        Self {
            sources,
            documents,
            max,
            used: Rc::new(Cell::new(0)),
            base: Rc::new(RefCell::new(None)),
        }
    }
    /// Give the next constructed tree this base URI.
    pub fn set_next_base(&self, base: Option<String>) {
        *self.base.borrow_mut() = base;
    }
    pub fn construct(
        &self,
        xml: String,
        ty: Option<&SequenceType>,
        type_error: &str,
    ) -> Result<Value<'a>, Diagnostic> {
        let size = xml
            .len()
            .checked_add("<_rust_xslt_document></_rust_xslt_document>".len())
            .ok_or_else(|| Diagnostic::new("XPDY0130", "temporary-tree limit exceeded", "run"))?;
        if size > self.max.saturating_sub(self.used.get()) {
            return Err(Diagnostic::new(
                "XPDY0130",
                "temporary-tree source-byte limit exceeded",
                "run",
            ));
        }
        self.used.set(self.used.get() + size);
        let base = base_attribute(self.base.borrow_mut().take());
        let text: &'a str = self
            .sources
            .alloc(format!(
                "<_rust_xslt_document{base}>{xml}</_rust_xslt_document>"
            ))
            .as_str();
        let doc: &'a roxmltree::Document<'a> = self.documents.alloc(crate::parse(text, "run")?);
        let root = XNode::fragment(doc.root_element());
        if let Some(ty) = ty {
            ty.convert(
                root.children().map(|n| Item::Node(n.detached())).collect(),
                type_error,
            )
        } else {
            Ok(vec![Item::Node(root)])
        }
    }
}
