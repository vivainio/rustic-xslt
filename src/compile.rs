use crate::whitespace::xml_space;
use crate::{
    Diagnostic, Stylesheet,
    xpath::{self, Expr},
};
use roxmltree::Node;
use std::collections::{BTreeMap, BTreeSet};
pub(crate) const XSL: &str = "http://www.w3.org/1999/XSL/Transform";

#[derive(Debug)]
pub(crate) enum Instruction {
    Text(String),
    /// Text with `{expression}` value templates (expand-text).
    TextValue(Vec<Expr>),
    Value(Expr, Option<Vec<Expr>>, Option<bool>),
    /// `disable-output-escaping`: the text its instructions write is output unescaped.
    Unescaped(Vec<Instruction>),
    ValueBody(Content),
    Apply(Expr, String, Vec<Sort>, Vec<Binding>),
    Copy {
        select: Option<Expr>,
        namespaces: bool,
        inherit: bool,
        sets: Vec<Instruction>,
        body: Vec<Instruction>,
    },
    CopyOf(Expr, bool),
    Document(Vec<Instruction>),
    Sequence(Expr),
    MapEntry {
        key: Expr,
        body: Vec<Instruction>,
    },
    Map(Vec<Instruction>),
    ComputedElement(ComputedName, bool, Vec<Instruction>),
    Attribute(ComputedName, Content),
    Comment(Content),
    /// Content, `terminate`, and the `error-code` value template with its namespace bindings.
    Message(
        Content,
        Terminate,
        Option<(Vec<Expr>, BTreeMap<String, String>)>,
    ),
    /// The failing branch of `xsl:assert`: raises XTMM9001 with the message text.
    AssertFailure(Content),
    Pi(Vec<Expr>, Content),
    Element {
        element: crate::result::Element,
        in_scope_namespaces: BTreeMap<String, String>,
        attributes: Vec<(crate::result::Name, Vec<Expr>)>,
        body: Vec<Instruction>,
    },
    ForEach(Expr, Vec<Sort>, Vec<Instruction>),
    ForEachGroup(Expr, Grouping, Vec<Sort>, Vec<Instruction>),
    If(Expr, Vec<Instruction>),
    Choose(Vec<(Option<Expr>, Vec<Instruction>)>),
    Bind(Binding),
    Call(String, Vec<Binding>),
    NextMatch(Vec<Binding>),
    ApplyImports(Vec<Binding>),
    UseSets(Vec<String>),
    Number(Box<NumberSpec>),
    Iterate {
        select: Expr,
        params: Vec<Binding>,
        on_completion: Vec<Instruction>,
        body: Vec<Instruction>,
    },
    NextIteration(Vec<Binding>),
    Try {
        body: Vec<Instruction>,
        catches: Vec<Catch>,
    },
    WherePopulated(Vec<Instruction>),
    /// `xsl:on-empty` / `xsl:on-non-empty` markers in a conditional constructor.
    OnEmpty(Vec<Instruction>),
    OnNonEmpty(Vec<Instruction>),
    /// A sequence constructor containing conditional content.
    Populated {
        main: Vec<Instruction>,
        has_on_empty: bool,
    },
    ResultDocument(Box<ResultDocumentSpec>),
    Namespace(Vec<Expr>, Content),
    Break(Vec<Instruction>),
    AnalyzeString {
        select: Expr,
        regex: Vec<Expr>,
        flags: Vec<Expr>,
        matching: Vec<Instruction>,
        non_matching: Vec<Instruction>,
    },
    LiteralAttributes(Vec<(crate::result::Name, Vec<Expr>)>),
}
/// An `xsl:catch` clause; `errors` holds (namespace, local) name tests where `None` is a wildcard.
#[derive(Debug)]
pub(crate) struct Catch {
    pub errors: Vec<(Option<String>, Option<String>)>,
    pub body: Vec<Instruction>,
}
/// A secondary result created by `xsl:result-document`.
#[derive(Debug)]
pub(crate) struct ResultDocumentSpec {
    pub href: Vec<Expr>,
    pub method: Option<Vec<Expr>>,
    pub format: Option<(Vec<Expr>, BTreeMap<String, String>)>,
    pub omit_declaration: Option<Vec<Expr>>,
    pub standalone: Option<Vec<Expr>>,
    pub byte_order_mark: Option<Vec<Expr>>,
    pub indent: Option<Vec<Expr>>,
    pub escape_uri_attributes: Option<Vec<Expr>>,
    pub undeclare_prefixes: Option<Vec<Expr>>,
    pub include_content_type: Option<Vec<Expr>>,
    pub media_type: Option<Vec<Expr>>,
    pub encoding: Option<Vec<Expr>>,
    pub output_version: Option<Vec<Expr>>,
    pub cdata: Option<(Vec<Expr>, BTreeMap<String, String>)>,
    pub character_maps: Vec<String>,
    pub doctype_public: Option<Vec<Expr>>,
    pub doctype_system: Option<Vec<Expr>>,
    /// Elements (expanded names) that `indent` leaves untouched.
    pub suppress_indentation: Vec<String>,
    pub item_separator: Option<Vec<Expr>>,
    pub body: Vec<Instruction>,
}
pub(crate) const ERROR_NAMESPACE: &str = "http://www.w3.org/2005/xqt-errors";
pub(crate) const ERROR_VARIABLES: [&str; 7] = [
    "code",
    "description",
    "value",
    "module",
    "line-number",
    "column-number",
    "additional",
];
#[derive(Debug, Default)]
pub(crate) struct AttributeSet {
    pub uses: Vec<String>,
    pub body: Vec<Instruction>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NumberLevel {
    Single,
    Multiple,
    Any,
}
#[derive(Debug)]
pub(crate) struct NumberSpec {
    pub value: Option<Expr>,
    pub select: Option<Expr>,
    pub level: NumberLevel,
    pub count: Option<Vec<crate::pattern::Branch>>,
    pub from: Option<Vec<crate::pattern::Branch>>,
    pub format: Vec<Expr>,
    pub ordinal: Vec<Expr>,
    pub letter_value: Option<Vec<Expr>>,
    pub lang: Option<Vec<Expr>>,
    pub grouping_separator: Vec<Expr>,
    pub grouping_size: Vec<Expr>,
    pub start_at: Option<Vec<Expr>>,
}
#[derive(Debug)]
pub(crate) enum Grouping {
    By(Expr, bool, crate::collation::Collation),
    Adjacent(Expr, bool, crate::collation::Collation),
    Starting(Vec<crate::pattern::Branch>),
    Ending(Vec<crate::pattern::Branch>),
}
/// Sort settings that are attribute value templates, resolved when the sort runs.
#[derive(Debug, Clone, Default)]
pub(crate) struct DynamicSort {
    pub stable: Option<Vec<Expr>>,
    pub data_type: Option<Vec<Expr>>,
    pub order: Option<Vec<Expr>>,
    pub case_order: Option<Vec<Expr>>,
    pub collation: Option<Vec<Expr>>,
    pub lang: Option<Vec<Expr>>,
}
#[derive(Debug, Clone)]
pub(crate) struct Sort {
    pub dynamic: DynamicSort,
    pub collation: Option<crate::collation::Collation>,
    pub select: Expr,
    pub numeric: bool,
    /// No data-type was given: key values keep their types (numbers sort numerically).
    pub typed: bool,
    pub descending: bool,
    pub case_order: String,
}
impl Sort {
    pub(crate) fn expressions(&self) -> impl Iterator<Item = &Expr> {
        std::iter::once(&self.select).chain(
            [
                &self.dynamic.stable,
                &self.dynamic.data_type,
                &self.dynamic.order,
                &self.dynamic.case_order,
                &self.dynamic.collation,
                &self.dynamic.lang,
            ]
            .into_iter()
            .flatten()
            .flatten(),
        )
    }
}
#[derive(Debug)]
pub(crate) struct ComputedName {
    pub parts: Vec<Expr>,
    pub namespace: Option<Vec<Expr>>,
    pub bindings: BTreeMap<String, String>,
}
/// The `terminate` property of `xsl:message`: fixed, or a value template evaluated at run time.
#[derive(Debug)]
pub(crate) enum Terminate {
    Fixed(bool),
    Dynamic(Vec<Expr>),
}
#[derive(Debug)]
pub(crate) enum Content {
    Select(Expr, Vec<Expr>),
    Body(Vec<Instruction>, Vec<Expr>),
}
#[derive(Debug)]
pub(crate) enum BindingValue {
    Select(Expr),
    Body(Vec<Instruction>),
    Raw(Vec<Instruction>),
    Document(Vec<Instruction>),
}
#[derive(Debug)]
pub(crate) struct Binding {
    pub name: String,
    pub value: BindingValue,
    pub parameter: bool,
    pub required: bool,
    pub implicit_required: bool,
    pub tunnel: bool,
    pub ty: Option<crate::seqtype::SequenceType>,
    /// Static base URI of the declaration: the base URI of a temporary tree it builds.
    pub base_uri: Option<Box<str>>,
}
/// `xsl:global-context-item`: the type of the initial context item and whether one is required.
#[derive(Debug, Clone)]
pub(crate) struct GlobalContext {
    pub ty: Option<crate::seqtype::SequenceType>,
    /// The declared `as` text with whitespace removed, to compare declarations.
    pub ty_text: String,
    pub usage: ContextUse,
}
thread_local! {
    /// Modules that have already declared a global context item.
    static GLOBAL_CONTEXT_MODULES: std::cell::RefCell<Vec<u64>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Greater than zero while a used (library) package is being compiled.
    static IN_USED_PACKAGE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// Compile an `xsl:global-context-item`, check it against the module's others, and record it when
/// it belongs to the principal package (a library package's declaration is ignored).
fn global_context_item(n: Node<'_, '_>, sheet: &mut Stylesheet) -> Result<(), Diagnostic> {
    attrs(n, &["as", "use"])?;
    empty(n)?;
    let usage = match n.attribute("use").map(str::trim) {
        None | Some("optional") => ContextUse::Optional,
        Some("required") => ContextUse::Required,
        Some("absent") => ContextUse::Absent,
        Some(_) => return Err(static_error(n, "XTSE0020", "invalid use value")),
    };
    let ty_text: String = n
        .attribute("as")
        .map(|t| t.split_whitespace().collect())
        .unwrap_or_default();
    if usage == ContextUse::Absent && n.attribute("as").is_some() {
        return Err(static_error(
            n,
            "XTSE3089",
            "the as attribute is not allowed with use=\"absent\"",
        ));
    }
    let ty = match n.attribute("as") {
        Some(text) => {
            let ty = crate::seqtype::SequenceType::parse(text, &namespaces(n))?;
            if (ty.min, ty.max) != (1, 1) {
                return Err(static_error(n, "XTSE0020", "as must be an item type"));
            }
            Some(ty)
        }
        None => None,
    };
    let module = module_fingerprint(n);
    let duplicate = GLOBAL_CONTEXT_MODULES.with(|seen| {
        let mut seen = seen.borrow_mut();
        let duplicate = seen.contains(&module);
        seen.push(module);
        duplicate
    });
    if duplicate {
        return Err(static_error(
            n,
            "XTSE3087",
            "a module has more than one xsl:global-context-item",
        ));
    }
    if IN_USED_PACKAGE.with(std::cell::Cell::get) > 0 {
        return Ok(());
    }
    let declared = GlobalContext { ty, ty_text, usage };
    match &sheet.global_context {
        Some(existing)
            if existing.ty_text != declared.ty_text || existing.usage != declared.usage =>
        {
            Err(static_error(
                n,
                "XTSE3087",
                "the modules of a package declare different global context items",
            ))
        }
        Some(_) => Ok(()),
        None => {
            sheet.global_context = Some(declared);
            Ok(())
        }
    }
}
/// How a template treats its context item (`xsl:context-item`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ContextUse {
    Required,
    Optional,
    Absent,
}
/// `xsl:context-item`: the item type the caller must supply, and whether one is required.
#[derive(Debug)]
pub(crate) struct ContextItem {
    pub ty: Option<crate::seqtype::SequenceType>,
    pub usage: ContextUse,
}
#[derive(Debug)]
pub(crate) struct Template {
    pub context_item: Option<Box<ContextItem>>,
    /// `public`, `private`, `final` or `abstract`.
    pub visibility: &'static str,
    pub pattern: Option<Vec<crate::pattern::Branch>>,
    pub modes: Vec<String>,
    pub priority: Option<f64>,
    pub name: Option<String>,
    pub params: Vec<Binding>,
    pub result_type: Option<crate::seqtype::SequenceType>,
    pub body: Vec<Instruction>,
    /// Import precedence: declarations of importing modules outrank imported ones.
    pub precedence: u32,
}
fn error(n: Node<'_, '_>, message: impl Into<String>) -> Diagnostic {
    let pos = n.document().text_pos_at(n.range().start);
    Diagnostic {
        code: "RUST_XSLT_UNSUPPORTED".into(),
        message: message.into(),
        phase: "compile",
        line: pos.row,
        column: pos.col,
    }
}
/// Which behavior a `version` value selects: below 2.0 is XSLT 1.0 (backwards compatible), 2.x is
/// XSLT 2.0, and 3.0 or more is XSLT 3.0 (higher values run in forwards-compatible mode).
fn version_class(version: &str) -> u8 {
    match version.trim().parse::<f64>() {
        Ok(v) if v < 2.0 => 1,
        Ok(v) if v < 3.0 => 2,
        _ => 3,
    }
}
/// Whether anything but whitespace, comments and `xsl:fallback` follows `n` among its siblings.
fn has_following_content(n: Node<'_, '_>) -> bool {
    n.next_siblings().skip(1).any(|c| {
        c.is_element()
            && !(c.tag_name().namespace() == Some(XSL) && c.tag_name().name() == "fallback")
            || c.is_text() && !xml_space(c.text().unwrap_or_default())
    })
}
/// Whether an `xsl:break` or `xsl:next-iteration` is in a tail position of its `xsl:iterate`:
/// nothing follows it, and every enclosing instruction up to the iterate is an `xsl:if` or
/// `xsl:choose` (with its branches) that is itself last.
fn in_tail_position(n: Node<'_, '_>) -> bool {
    let is_xsl = |node: Node<'_, '_>, names: &[&str]| {
        node.is_element()
            && node.tag_name().namespace() == Some(XSL)
            && names.contains(&node.tag_name().name())
    };
    let mut current = n;
    loop {
        // The branches of an xsl:choose are alternatives, not following content.
        if !is_xsl(current, &["when", "otherwise", "catch"]) && has_following_content(current) {
            return false;
        }
        let Some(parent) = current.parent_element() else {
            return false;
        };
        if is_xsl(parent, &["iterate"]) {
            return true;
        }
        if !is_xsl(
            parent,
            &["if", "choose", "when", "otherwise", "try", "catch"],
        ) {
            return false;
        }
        current = parent;
    }
}
/// Record the first misplaced `xsl:break` / `xsl:next-iteration` of the current iterate body.
fn note_tail_position(n: Node<'_, '_>) {
    if !in_tail_position(n) {
        PENDING_TAIL_ERROR.with(|pending| {
            pending.borrow_mut().get_or_insert_with(|| {
                static_error(
                    n,
                    "XTSE3120",
                    "xsl:break and xsl:next-iteration must be in tail position of the xsl:iterate body",
                )
            });
        });
    }
}
/// Every element name XSLT 3.0 defines (an XSLT element outside this list is simply invalid).
const KNOWN_XSLT_ELEMENTS: &[&str] = &[
    "accept",
    "accumulator",
    "accumulator-rule",
    "analyze-string",
    "apply-imports",
    "apply-templates",
    "assert",
    "attribute",
    "attribute-set",
    "break",
    "call-template",
    "catch",
    "character-map",
    "choose",
    "comment",
    "context-item",
    "copy",
    "copy-of",
    "decimal-format",
    "document",
    "element",
    "evaluate",
    "expose",
    "fallback",
    "for-each",
    "for-each-group",
    "fork",
    "function",
    "global-context-item",
    "if",
    "import",
    "import-schema",
    "include",
    "iterate",
    "key",
    "map",
    "map-entry",
    "matching-substring",
    "merge",
    "merge-action",
    "merge-key",
    "merge-source",
    "message",
    "mode",
    "namespace",
    "namespace-alias",
    "next-iteration",
    "next-match",
    "non-matching-substring",
    "number",
    "on-completion",
    "on-empty",
    "on-non-empty",
    "otherwise",
    "output",
    "output-character",
    "override",
    "package",
    "param",
    "perform-sort",
    "preserve-space",
    "processing-instruction",
    "result-document",
    "sequence",
    "sort",
    "source-document",
    "strip-space",
    "stylesheet",
    "template",
    "text",
    "transform",
    "try",
    "use-package",
    "value-of",
    "variable",
    "when",
    "where-populated",
    "with-param",
];
/// Elements that are only valid as top-level declarations.
const DECLARATION_ELEMENTS: &[&str] = &[
    "accept",
    "accumulator",
    "attribute-set",
    "character-map",
    "decimal-format",
    "expose",
    "function",
    "global-context-item",
    "import",
    "import-schema",
    "include",
    "key",
    "mode",
    "namespace-alias",
    "output",
    "override",
    "package",
    "param",
    "preserve-space",
    "strip-space",
    "stylesheet",
    "template",
    "transform",
    "use-package",
    "variable",
];
/// Elements that are only valid as children of particular instructions.
const SUBORDINATE_ELEMENTS: &[&str] = &[
    "catch",
    "context-item",
    "matching-substring",
    "merge-action",
    "merge-key",
    "merge-source",
    "non-matching-substring",
    "on-completion",
    "otherwise",
    "output-character",
    "sort",
    "when",
    "with-param",
];
/// The version in effect at `n`, from its nearest `version` attribute (0.0 when none is found).
fn effective_version(n: Node<'_, '_>) -> f64 {
    for ancestor in n.ancestors().filter(Node::is_element) {
        let version = if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("version")
        } else {
            ancestor.attribute((XSL, "version"))
        };
        if let Some(version) = version {
            return version.trim().parse().unwrap_or(0.0);
        }
    }
    0.0
}
/// Forwards-compatible mode: the version in effect is later than this processor's.
fn forwards_compatible(n: Node<'_, '_>) -> bool {
    effective_version(n) > 3.0
}
fn xslt_version(n: Node<'_, '_>) -> u8 {
    let root = n.document().root_element();
    let version = if root.tag_name().namespace() == Some(XSL) {
        root.attribute("version")
    } else {
        root.attribute((XSL, "version"))
    };
    version.map_or(3, version_class)
}
fn static_error(n: Node<'_, '_>, code: &str, message: impl Into<String>) -> Diagnostic {
    let mut e = error(n, message);
    e.code = code.into();
    e
}
fn component_name(n: Node<'_, '_>, text: &str) -> Result<String, Diagnostic> {
    // Unlike XPath's built-in function/type prefixes, component prefixes must
    // actually be declared in the stylesheet.
    let mut bindings: BTreeMap<String, String> = n
        .namespaces()
        .filter_map(|ns| ns.name().map(|p| (p.into(), ns.uri().into())))
        .collect();
    bindings.insert("xml".into(), "http://www.w3.org/XML/1998/namespace".into());
    crate::qname::resolve(text.trim(), &bindings, "XTSE0020").map_err(|mut e| {
        let pos = n.document().text_pos_at(n.range().start);
        e.line = pos.row;
        e.column = pos.col;
        e
    })
}
fn check_component_namespace(
    n: Node<'_, '_>,
    name: &str,
    initial_template: bool,
) -> Result<(), Diagnostic> {
    let (uri, local) = crate::qname::parts(name);
    if initial_template && uri == Some(XSL) && local == "initial-template" {
        return Ok(());
    }
    if matches!(
        uri,
        Some(
            XSL | "http://www.w3.org/2005/xpath-functions"
                | "http://www.w3.org/2005/xpath-functions/math"
                | "http://www.w3.org/2005/xpath-functions/map"
                | "http://www.w3.org/2005/xpath-functions/array"
                | "http://www.w3.org/XML/1998/namespace"
                | "http://www.w3.org/2001/XMLSchema"
                | "http://www.w3.org/2001/XMLSchema-instance"
                | "http://www.w3.org/2005/xqt-errors"
                | "http://www.w3.org/2000/xmlns/"
        )
    ) {
        return Err(static_error(
            n,
            "XTSE0080",
            format!("reserved component namespace: {name}"),
        ));
    }
    Ok(())
}
fn unqualified_attribute<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value())
}
fn required<'a>(n: Node<'a, '_>, a: &str) -> Result<&'a str, Diagnostic> {
    unqualified_attribute(n, a)
        .ok_or_else(|| static_error(n, "XTSE0010", format!("missing required attribute: {a}")))
}

fn choose_branches<'a>(n: Node<'a, 'a>) -> Result<Vec<(Option<Expr>, Node<'a, 'a>)>, Diagnostic> {
    attrs(n, &[])?;
    let mut branches = vec![];
    let mut otherwise = false;
    for c in n.children() {
        if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
            return Err(static_error(c, "XTSE0010", "unexpected text in xsl:choose"));
        }
        if !c.is_element() || use_when_excludes(c)? {
            continue;
        }
        if otherwise || c.tag_name().namespace() != Some(XSL) {
            return Err(static_error(c, "XTSE0010", "invalid xsl:choose branch"));
        }
        let test = match c.tag_name().name() {
            "when" => {
                attrs(c, &["test"])?;
                Some(expr(c, required(c, "test")?)?)
            }
            "otherwise" if !branches.is_empty() => {
                attrs(c, &[])?;
                otherwise = true;
                None
            }
            _ => {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "xsl:choose requires xsl:when followed by optional xsl:otherwise",
                ));
            }
        };
        branches.push((test, c));
    }
    if branches.is_empty() {
        return Err(static_error(
            n,
            "XTSE0010",
            "xsl:choose requires at least one xsl:when",
        ));
    }
    Ok(branches)
}
thread_local! {
    /// Whether the principal module runs in backwards-compatible mode, to spot modules that differ.
    static PRINCIPAL_BC: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static MODULE_BASE_URI: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}
thread_local! {
    /// URIs of the modules currently being processed, outermost first.
    static MODULE_STACK: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// Marks a module as being processed until dropped.
struct ModuleGuard(bool);
impl Drop for ModuleGuard {
    fn drop(&mut self) {
        if self.0 {
            MODULE_STACK.with(|stack| {
                stack.borrow_mut().pop();
            });
        }
    }
}
/// Enter a module, failing at once with `code` when it is already being processed.
fn enter_module(uri: Option<&str>, n: Node<'_, '_>, code: &str) -> Result<ModuleGuard, Diagnostic> {
    let Some(uri) = uri else {
        return Ok(ModuleGuard(false));
    };
    MODULE_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        if stack.iter().any(|open| open == uri) {
            return Err(static_error(
                n,
                code,
                "stylesheet module includes or imports itself",
            ));
        }
        stack.push(uri.to_owned());
        Ok(ModuleGuard(true))
    })
}
fn with_module_base<T>(base: Option<String>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<String>);
    impl Drop for Restore {
        fn drop(&mut self) {
            MODULE_BASE_URI.with(|value| *value.borrow_mut() = self.0.take());
        }
    }
    let old = MODULE_BASE_URI.with(|value| std::mem::replace(&mut *value.borrow_mut(), base));
    let _restore = Restore(old);
    f()
}
/// Out of line: `binding` sits on the deeply recursive compile path, so its frame stays small.
#[inline(never)]
/// A `count` or `from` value that is not a pattern is XTSE0340, whatever the parser called it.
fn invalid_pattern_code(n: Node<'_, '_>, e: Diagnostic) -> Diagnostic {
    if matches!(e.code.as_str(), "RUST_XSLT_UNSUPPORTED" | "XPST0003") {
        static_error(n, "XTSE0340", e.message)
    } else {
        e
    }
}

fn binding_base_uri(n: Node<'_, '_>) -> Option<Box<str>> {
    stylesheet_base_uri(n).map(String::into_boxed_str)
}
#[inline(never)]
fn stylesheet_base_uri(n: Node<'_, '_>) -> Option<String> {
    let ancestors: Vec<_> = n.ancestors().collect();
    let mut base = MODULE_BASE_URI.with(|value| value.borrow().clone());
    for node in ancestors.into_iter().rev() {
        if let Some(reference) = node.attribute(("http://www.w3.org/XML/1998/namespace", "base")) {
            base = crate::uri_resolution::resolve(reference, base.as_deref()).ok();
        }
    }
    base
}
/// In backwards-compatible mode set by a `version` below the stylesheet element, an attribute
/// value template or xsl:number value uses only the first item of a sequence.
fn first_item_in_compat_mode(n: Node<'_, '_>, e: Expr) -> Expr {
    if local_compat_mode(n) == Some("1") {
        let one = || Expr::Number(crate::number::Number::Integer(1.into()));
        Expr::Call("subsequence".into(), vec![e, one(), one()])
    } else {
        e
    }
}
/// `Some("1")` / `Some("0")` when a `version` attribute below the stylesheet element sets
/// backwards-compatible mode on or off; `None` when the stylesheet element's own version applies.
fn local_compat_mode(n: Node<'_, '_>) -> Option<&'static str> {
    let root = n.document().root_element();
    for ancestor in n.ancestors().filter(Node::is_element) {
        if ancestor == root {
            // An included or imported module may use another mode than the principal one.
            let own = if root.tag_name().namespace() == Some(XSL) {
                root.attribute("version")
            } else {
                root.attribute((XSL, "version"))
            };
            let principal = PRINCIPAL_BC.with(std::cell::Cell::get)?;
            let module = version_class(own?) == 1;
            return (module != principal).then_some(if module { "1" } else { "0" });
        }
        let version = ancestor
            .attributes()
            .find(|a| {
                a.name() == "version"
                    && if ancestor.tag_name().namespace() == Some(XSL) {
                        a.namespace().is_none()
                    } else {
                        a.namespace() == Some(XSL)
                    }
            })
            .map(|a| a.value());
        if let Some(version) = version {
            return version
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| if v < 2.0 { "1" } else { "0" });
        }
    }
    None
}
/// The in-scope `default-collation`: the first recognised URI of the nearest declaring
/// ancestor. `None` means the codepoint collation.
fn default_collation(n: Node<'_, '_>) -> Option<String> {
    let list = n.ancestors().find_map(|ancestor| {
        if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("default-collation")
        } else {
            ancestor.attribute((XSL, "default-collation"))
        }
    })?;
    let uri = list
        .split([' ', '\t', '\r', '\n'])
        .filter(|u| !u.is_empty())
        .find(|u| crate::collation::Collation::parse(u).is_ok())?;
    (uri != "http://www.w3.org/2005/xpath-functions/collation/codepoint").then(|| uri.to_owned())
}
fn namespaces(n: Node<'_, '_>) -> BTreeMap<String, String> {
    let namespace_node = if n.is_element() {
        n
    } else {
        n.parent_element().unwrap_or(n)
    };
    let mut namespaces: BTreeMap<_, _> = namespace_node
        .namespaces()
        .map(|ns| (ns.name().unwrap_or("").into(), ns.uri().into()))
        .collect();
    if let Some(uri) = n.ancestors().find_map(|ancestor| {
        if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("xpath-default-namespace")
        } else {
            ancestor.attribute((XSL, "xpath-default-namespace"))
        }
    }) {
        namespaces.insert(
            crate::qname::XPATH_DEFAULT_NAMESPACE.into(),
            crate::qname::normalize_uri(uri),
        );
    }
    namespaces.insert("xml".into(), "http://www.w3.org/XML/1998/namespace".into());
    if let Some(uri) = default_collation(n) {
        namespaces.insert(xpath::DEFAULT_COLLATION.into(), uri);
    }
    if let Some(mode) = local_compat_mode(n) {
        namespaces.insert(xpath::COMPAT_MODE.into(), mode.into());
    }
    if let Some(uri) = stylesheet_base_uri(n) {
        namespaces.insert(xpath::STATIC_BASE_URI.into(), uri);
    }
    namespaces
        .entry("xs".into())
        .or_insert_with(|| "http://www.w3.org/2001/XMLSchema".into());
    namespaces
        .entry("fn".into())
        .or_insert_with(|| "http://www.w3.org/2005/xpath-functions".into());
    namespaces
}
fn expr(n: Node<'_, '_>, s: &str) -> Result<Expr, Diagnostic> {
    expression(n, s, false)
}
fn expression(n: Node<'_, '_>, s: &str, optional: bool) -> Result<Expr, Diagnostic> {
    let namespaces = namespaces(n);
    let parsed = if optional {
        xpath::parse_optional(s, namespaces)
    } else {
        xpath::parse(s, namespaces)
    };
    parsed.map_err(|mut e| {
        let pos = n.document().text_pos_at(n.range().start);
        e.line = pos.row;
        e.column = pos.col;
        e
    })
}
fn attrs(n: Node<'_, '_>, allowed: &[&str]) -> Result<(), Diagnostic> {
    excluded_uris(n)?;
    for a in n.attributes() {
        if n.tag_name().namespace() == Some(XSL)
            && n.tag_name().name() == "sequence"
            && a.namespace().is_none()
            && a.name() == "as"
        {
            return Err(static_error(
                n,
                "XTSE0090",
                "xsl:sequence does not have an as attribute",
            ));
        }
        if a.namespace() == Some(XSL) && n.tag_name().namespace() == Some(XSL) {
            return Err(static_error(
                n,
                "XTSE0090",
                format!(
                    "the {} attribute must be unprefixed on XSLT elements",
                    a.name()
                ),
            ));
        }
        if a.namespace() == Some("http://www.w3.org/XML/1998/namespace") && a.name() == "space" {
            continue;
        }
        if a.namespace().is_none() && a.name() == "default-mode" {
            default_mode(n)?;
            continue;
        }
        if a.namespace().is_none()
            && matches!(
                a.name(),
                "exclude-result-prefixes"
                    | "extension-element-prefixes"
                    | "xpath-default-namespace"
                    | "version"
            )
        {
            // Standard attributes that any XSLT element may carry.
            continue;
        }
        if a.namespace().is_none() && a.name() == "use-when" {
            continue;
        }
        if a.namespace().is_none()
            && n.tag_name().namespace() == Some(XSL)
            && matches!(a.name(), "validation" | "type")
            && matches!(
                n.tag_name().name(),
                "copy" | "copy-of" | "element" | "attribute" | "document" | "result-document"
            )
        {
            // Without a schema there are no types to validate against or annotate with:
            // strip, preserve and lax have no effect, and anything needing a schema is an error.
            if a.name() == "type" || a.value().trim() == "strict" {
                return Err(static_error(
                    n,
                    "XTSE1660",
                    "this processor is not schema-aware: validation and type are not available",
                ));
            }
            if !matches!(a.value().trim(), "strip" | "preserve" | "lax") {
                return Err(static_error(n, "XTSE0020", "invalid validation value"));
            }
            continue;
        }
        if a.namespace().is_none()
            && a.name() == "input-type-annotations"
            && matches!(n.tag_name().name(), "stylesheet" | "transform")
            && n.tag_name().namespace() == Some(XSL)
        {
            if !matches!(a.value().trim(), "strip" | "preserve" | "unspecified") {
                return Err(static_error(
                    n,
                    "XTSE0020",
                    "invalid input-type-annotations value",
                ));
            }
            continue;
        }
        if a.name() == "default-collation"
            && (a.namespace().is_none() && n.tag_name().namespace() == Some(XSL)
                || a.namespace() == Some(XSL))
        {
            // Applied by `default_collation` when expressions are parsed.
            let list = a.value();
            if !list
                .split_whitespace()
                .any(|u| crate::collation::Collation::parse(u).is_ok())
            {
                return Err(static_error(
                    n,
                    "XTSE0125",
                    "default-collation contains no recognized collation URI",
                ));
            }
            continue;
        }
        if a.namespace().is_none() && a.name() == "expand-text" {
            boolean_attribute(n, "expand-text", false)?;
            continue;
        }
        if n.tag_name().namespace() == Some(XSL) && a.namespace().is_some_and(|uri| uri != XSL) {
            continue;
        }
        if (a.namespace().is_some() || !allowed.contains(&a.name()))
            && n.tag_name().namespace() == Some(XSL)
            && forwards_compatible(n)
        {
            // Forwards-compatible mode ignores attributes this version does not define.
            continue;
        }
        if a.namespace().is_some() || !allowed.contains(&a.name()) {
            if n.tag_name().namespace() == Some(XSL)
                && matches!(n.tag_name().name(), "variable" | "param" | "with-param")
            {
                // Visibility is a valid (but not yet implemented) property of
                // global variables; parameters and local variables cannot use it.
                let global_variable_visibility = a.namespace().is_none()
                    && a.name() == "visibility"
                    && n.tag_name().name() == "variable"
                    && n.parent_element().is_some_and(|parent| {
                        parent.tag_name().namespace() == Some(XSL)
                            && matches!(
                                parent.tag_name().name(),
                                "stylesheet" | "transform" | "package"
                            )
                    });
                let unsupported_standard = a.namespace().is_none()
                    && matches!(
                        a.name(),
                        "default-collation"
                            | "default-validation"
                            | "extension-element-prefixes"
                            | "version"
                    );
                if !global_variable_visibility && !unsupported_standard {
                    return Err(static_error(
                        n,
                        "XTSE0090",
                        format!("invalid attribute: {}", a.name()),
                    ));
                }
            }
            // Real XSLT attributes this engine does not implement stay "unsupported"; any other
            // unqualified attribute is simply not allowed on the element (XTSE0090).
            let implemented_elsewhere = a.namespace().is_some()
                || a.name().starts_with('_')
                || matches!(
                    a.name(),
                    "default-collation"
                        | "default-validation"
                        | "extension-element-prefixes"
                        | "version"
                        | "visibility"
                        | "validation"
                        | "type"
                        | "package-version"
                        | "package-name"
                        | "streamable"
                        | "use-accumulators"
                        | "copy-accumulators"
                        | "input-type-annotations"
                        | "override-extension-function"
                        | "new-each-time"
                        | "normalization-form"
                        | "on-multiple-match"
                        | "warning-on-multiple-match"
                        | "warning-on-no-match"
                        | "identity-sensitive"
                        | "cache"
                );
            if !implemented_elsewhere && n.tag_name().namespace() == Some(XSL) {
                return Err(static_error(
                    n,
                    "XTSE0090",
                    format!("invalid attribute: {}", a.name()),
                ));
            }
            return Err(error(n, format!("unsupported attribute: {}", a.name())));
        }
    }
    Ok(())
}
/// The error code for an instruction that has both a select attribute and content.
fn select_with_content_code(n: Node<'_, '_>) -> &'static str {
    if n.tag_name().namespace() != Some(XSL) || n.attribute("select").is_none() {
        return "XTSE0260";
    }
    match n.tag_name().name() {
        "attribute" => "XTSE0840",
        "processing-instruction" => "XTSE0880",
        "namespace" => "XTSE0910",
        "comment" => "XTSE0940",
        "sort" => "XTSE1015",
        "break" | "on-completion" => "XTSE3125",
        "catch" => "XTSE3150",
        _ => "XTSE0260",
    }
}
fn empty(n: Node<'_, '_>) -> Result<(), Diagnostic> {
    if n.children()
        .any(|c| c.is_element() || c.is_text() && !xml_space(c.text().unwrap_or_default()))
    {
        return Err(static_error(
            n,
            select_with_content_code(n),
            "this element must be empty",
        ));
    }
    Ok(())
}
fn required_empty(n: Node<'_, '_>) -> Result<(), Diagnostic> {
    let preserve_whitespace = n
        .ancestors()
        .filter_map(|ancestor| {
            ancestor.attribute(("http://www.w3.org/XML/1998/namespace", "space"))
        })
        .next()
        == Some("preserve");
    for child in n.children() {
        if child.is_element() && !use_when_excludes(child)?
            || child.is_text()
                && (preserve_whitespace || !xml_space(child.text().unwrap_or_default()))
        {
            return Err(static_error(
                n,
                select_with_content_code(n),
                "instruction must be empty",
            ));
        }
    }
    Ok(())
}
fn sequence_select_content(n: Node<'_, '_>) -> Result<(), Diagnostic> {
    let preserve_whitespace = n
        .ancestors()
        .filter_map(|ancestor| {
            ancestor.attribute(("http://www.w3.org/XML/1998/namespace", "space"))
        })
        .next()
        == Some("preserve");
    if n.children().any(|child| {
        child.is_text() && (preserve_whitespace || !xml_space(child.text().unwrap_or_default()))
            || child.is_element()
                && !(child.tag_name().namespace() == Some(XSL)
                    && child.tag_name().name() == "fallback")
    }) {
        return Err(static_error(
            n,
            "XTSE3185",
            "select cannot be combined with sequence constructor content",
        ));
    }
    Ok(())
}
fn boolean_value(n: Node<'_, '_>, value: Option<&str>, default: bool) -> Result<bool, Diagnostic> {
    match value.map(str::trim) {
        None => Ok(default),
        Some("yes" | "true" | "1") => Ok(true),
        Some("no" | "false" | "0") => Ok(false),
        _ => {
            let mut e = error(n, "invalid boolean stylesheet attribute");
            e.code = "XTSE0020".into();
            Err(e)
        }
    }
}
fn boolean_attribute(n: Node<'_, '_>, name: &str, default: bool) -> Result<bool, Diagnostic> {
    boolean_value(n, n.attribute(name), default)
}
fn standalone(n: Node<'_, '_>) -> Result<Option<bool>, Diagnostic> {
    match n.attribute("standalone").map(str::trim) {
        None | Some("omit") => Ok(None),
        value => boolean_value(n, value, false).map(Some),
    }
}
fn binding(n: Node<'_, '_>, parameter: bool, depth: usize) -> Result<Binding, Diagnostic> {
    let declaration = n.tag_name().name() == "param";
    if !declaration && n.attribute("required").is_some() {
        return Err(static_error(
            n,
            "XTSE0090",
            "required is only allowed on xsl:param",
        ));
    }
    // Global variables (also inside xsl:override) can carry a visibility, but only in XSLT 3.0 and
    // not when static. Parameters cannot.
    let global = n.parent_element().is_some_and(|parent| {
        parent.tag_name().namespace() == Some(XSL)
            && matches!(
                parent.tag_name().name(),
                "stylesheet" | "transform" | "package" | "override"
            )
    });
    let visibility = n.attribute("visibility");
    let is_static = n
        .attribute("static")
        .is_some_and(|v| matches!(v.trim(), "yes" | "true" | "1"));
    if let Some(visibility) = visibility
        && !declaration
        && global
    {
        if is_static || xslt_version(n) < 3 {
            return Err(static_error(
                n,
                "XTSE0090",
                "visibility is not allowed here",
            ));
        }
        if !matches!(
            visibility.trim(),
            "public" | "private" | "final" | "abstract"
        ) {
            return Err(static_error(n, "XTSE0020", "invalid visibility"));
        }
    }
    attrs(
        n,
        if declaration {
            &["name", "select", "as", "required", "tunnel", "static"][..]
        } else if parameter {
            &["name", "select", "as", "tunnel"][..]
        } else if global {
            &["name", "select", "as", "static", "visibility"][..]
        } else {
            &["name", "select", "as", "static"][..]
        },
    )?;
    let tunnel = parameter && boolean_attribute(n, "tunnel", false)?;
    if declaration
        && tunnel
        && n.parent_element().is_none_or(|p| {
            p.tag_name().namespace() != Some(XSL) || p.tag_name().name() != "template"
        })
    {
        return Err(static_error(
            n,
            "XTSE0020",
            "tunnel parameters must belong to a template",
        ));
    }
    let mandatory = declaration && boolean_attribute(n, "required", false)?;
    if mandatory
        && (n.attribute("select").is_some()
            || n.children()
                .any(|c| c.is_element() || c.is_text() && !xml_space(c.text().unwrap_or_default())))
    {
        return Err(static_error(
            n,
            "XTSE0010",
            "required parameters cannot have a default value",
        ));
    }
    let ty = n
        .attribute("as")
        .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(n)))
        .transpose()?;
    let id = component_name(
        n,
        n.attribute("name")
            .ok_or_else(|| static_error(n, "XTSE0010", "binding requires a name"))?,
    )?;
    check_component_namespace(n, &id, false)?;
    let value = if let Some(s) = n.attribute("select") {
        // A select attribute together with content is XTSE0620 for variables and parameters.
        empty(n).map_err(|mut e| {
            e.code = "XTSE0620".into();
            e
        })?;
        BindingValue::Select(expr(n, s)?)
    } else {
        let body = body(n, depth + 1, false)?;
        if mandatory && !body.is_empty() {
            return Err(static_error(
                n,
                "XTSE0010",
                "required parameters cannot have a default value",
            ));
        }
        if body.is_empty() {
            BindingValue::Select(if ty.is_some() {
                Expr::Sequence(vec![])
            } else {
                Expr::String(String::new())
            })
        } else if ty.is_some() && body.len() == 1 && matches!(body[0], Instruction::Document(_)) {
            let Instruction::Document(body) = body.into_iter().next().unwrap() else {
                unreachable!()
            };
            BindingValue::Document(body)
        } else if ty.is_some() && body.len() == 1 && matches!(body[0], Instruction::Sequence(_)) {
            let Instruction::Sequence(e) = body.into_iter().next().unwrap() else {
                unreachable!()
            };
            BindingValue::Select(e)
        } else if ty.is_some()
            && raw_result_body(&body)
            && (!element_result_body(&body)
                || top_sequence(&body)
                || body.iter().all(|i| matches!(i, Instruction::Bind(_))))
        {
            BindingValue::Raw(body)
        } else {
            if ty.as_ref().is_some_and(|ty| {
                matches!(
                    ty.kind,
                    crate::seqtype::Kind::Attribute | crate::seqtype::Kind::NamedAttribute(_)
                )
            }) {
                return Err(error(
                    n,
                    "standalone attribute constructor sequences are not implemented yet",
                ));
            }
            if ty.is_some() && top_sequence(&body) {
                return Err(error(
                    n,
                    "mixed typed constructor sequences are not implemented yet",
                ));
            }
            BindingValue::Body(body)
        }
    };
    let implicit_required = declaration
        && n.attribute("select").is_none()
        && ty.as_ref().is_some_and(|ty| ty.min > 0)
        && matches!(&value, BindingValue::Select(Expr::Sequence(es)) if es.is_empty());
    Ok(Binding {
        name: id,
        value,
        parameter,
        required: mandatory,
        implicit_required,
        tunnel,
        ty,
        base_uri: binding_base_uri(n),
    })
}
// Typed mixed top-level atomic/node sequences need a raw XDM collector. Do not
// silently turn those atomics into text while the collector is still pending.
fn top_sequence(body: &[Instruction]) -> bool {
    body.iter().any(|i| match i {
        Instruction::Sequence(_)
        | Instruction::MapEntry { .. }
        | Instruction::Map(_)
        | Instruction::Call(_, _)
        | Instruction::NextMatch(_)
        | Instruction::ApplyImports(_)
        | Instruction::CopyOf(..)
        | Instruction::Copy { .. }
        | Instruction::Document(_) => true,
        Instruction::ForEach(_, _, b)
        | Instruction::ForEachGroup(_, _, _, b)
        | Instruction::If(_, b) => top_sequence(b),
        Instruction::Choose(bs) => bs.iter().any(|(_, b)| top_sequence(b)),
        _ => false,
    })
}
pub(crate) fn raw_result_body(body: &[Instruction]) -> bool {
    body.iter().all(|i| match i {
        Instruction::Sequence(_)
        | Instruction::MapEntry { .. }
        | Instruction::Map(_)
        | Instruction::CopyOf(..)
        | Instruction::Copy { .. }
        | Instruction::Apply(..)
        | Instruction::Call(..)
        | Instruction::NextMatch(_)
        | Instruction::ApplyImports(_)
        | Instruction::Bind(_)
        | Instruction::Element { .. }
        | Instruction::ComputedElement(..)
        | Instruction::Document(_)
        | Instruction::Text(_)
        | Instruction::TextValue(_)
        | Instruction::Value(..)
        | Instruction::ValueBody(_)
        | Instruction::Comment(_)
        | Instruction::Message(..)
        | Instruction::Unescaped(_)
        | Instruction::AssertFailure(_)
        | Instruction::UseSets(_)
        | Instruction::Iterate { .. }
        | Instruction::NextIteration(_)
        | Instruction::Break(_)
        | Instruction::Number(_)
        | Instruction::WherePopulated(_)
        | Instruction::OnEmpty(_)
        | Instruction::OnNonEmpty(_)
        | Instruction::Populated { .. }
        | Instruction::Namespace(..)
        | Instruction::ResultDocument(_)
        | Instruction::Try { .. }
        | Instruction::AnalyzeString { .. }
        | Instruction::LiteralAttributes(_)
        | Instruction::Pi(..)
        | Instruction::Attribute(..) => true,
        Instruction::ForEach(_, _, body)
        | Instruction::ForEachGroup(_, _, _, body)
        | Instruction::If(_, body) => raw_result_body(body),
        Instruction::Choose(branches) => branches.iter().all(|(_, body)| raw_result_body(body)),
    })
}
fn element_result_body(body: &[Instruction]) -> bool {
    body.iter().all(|i| match i {
        Instruction::Element { .. } | Instruction::ComputedElement(..) | Instruction::Bind(_) => {
            true
        }
        Instruction::ForEach(_, _, body)
        | Instruction::ForEachGroup(_, _, _, body)
        | Instruction::If(_, body) => element_result_body(body),
        Instruction::Choose(branches) => branches.iter().all(|(_, body)| element_result_body(body)),
        _ => false,
    })
}
/// Whether `expand-text` is in force for a node: the nearest declaration wins.
fn expand_text(n: Node<'_, '_>) -> bool {
    for ancestor in n.ancestors().filter(|a| a.is_element()) {
        let value = if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("expand-text")
        } else {
            ancestor.attribute((XSL, "expand-text"))
        };
        if let Some(value) = value {
            return matches!(value.trim(), "yes" | "true" | "1");
        }
    }
    false
}
/// A text node, or a text value template when `expand-text` applies.
fn text_instruction(n: Node<'_, '_>, text: &str) -> Result<Instruction, Diagnostic> {
    if expand_text(n) && text.contains(['{', '}']) {
        Ok(Instruction::TextValue(avt(n, text)?))
    } else {
        Ok(Instruction::Text(text.into()))
    }
}
/// Evaluate a static `xsl:param`/`xsl:variable` now. It also remains an ordinary global,
/// taking any caller-supplied value. Kept out of line so the recursive module compiler's
/// stack frame stays small.
#[inline(never)]
fn register_static(n: Node<'_, '_>, b: &mut Binding) -> Result<(), Diagnostic> {
    boolean_attribute(n, "static", false)?;
    if !n
        .attribute("static")
        .is_some_and(|s| matches!(s.trim(), "yes" | "true" | "1"))
    {
        return Ok(());
    }
    if n.children()
        .any(|c| c.is_element() || c.is_text() && !xml_space(c.text().unwrap_or_default()))
    {
        return Err(static_error(
            n,
            "XTSE0010",
            "a static variable or parameter must not have content",
        ));
    }
    let supplied = (n.tag_name().name() == "param")
        .then(|| STATIC_OVERRIDES.with(|o| o.borrow().get(&b.name).cloned()))
        .flatten();
    let supplied_static = supplied.is_some();
    let value = match (supplied, n.attribute("select")) {
        (Some(value), _) => value,
        (None, Some(select)) => static_value(n, select)?,
        (None, None) => vec![xpath::Item::String(String::new())],
    };
    if supplied_static && let Some(expr) = constant_expr(&value) {
        // Dynamic references must see the supplied value, not the declared default, and a
        // supplied value satisfies `required="yes"`.
        b.value = BindingValue::Select(expr);
        b.required = false;
        b.implicit_required = false;
    }
    STATIC_VARIABLES.with(|v| v.borrow_mut().insert(b.name.clone(), value));
    Ok(())
}
/// Rebuild an expression for simple supplied static values: a string, number,
/// boolean or the empty sequence.
fn constant_expr(value: &xpath::Value<'_>) -> Option<xpath::Expr> {
    match value.as_slice() {
        [] => Some(xpath::Expr::Sequence(vec![])),
        [xpath::Item::String(s)] => Some(xpath::Expr::String(s.clone())),
        [xpath::Item::Number(n)] => Some(xpath::Expr::Number(n.clone())),
        [xpath::Item::Boolean(b)] => Some(xpath::Expr::Call(
            if *b { "true" } else { "false" }.into(),
            vec![],
        )),
        _ => None,
    }
}
thread_local! {
    /// Depth of lexically enclosing xsl:iterate instructions.
    static ITERATE_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// A misplaced xsl:break or xsl:next-iteration, reported once the iterate body has been
    /// compiled so that other errors in the body come first.
    static PENDING_TAIL_ERROR: std::cell::RefCell<Option<Diagnostic>> =
        const { std::cell::RefCell::new(None) };
    /// Values supplied by the caller for static `xsl:param` declarations.
    pub(crate) static STATIC_OVERRIDES: std::cell::RefCell<std::collections::BTreeMap<String, xpath::Value<'static>>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    static STATIC_VARIABLES: std::cell::RefCell<xpath::Variables<'static>> =
        std::cell::RefCell::new(xpath::Variables::new());
}
/// Evaluate a static (compile-time) expression such as a `use-when` condition.
fn static_value(n: Node<'_, '_>, source: &str) -> Result<xpath::Value<'static>, Diagnostic> {
    static_eval(n, &xpath::with_static_context(|| expr(n, source))?)
}
thread_local! {
    /// Static variables found by `prescan_static`: name, declaring module, position, value.
    static PRESCANNED: std::cell::RefCell<Vec<(String, u64, usize, xpath::Value<'static>)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static PRESCANNING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
/// Identify the module a node belongs to by its source text, which is the same in the pre-scan
/// and in the real compile (module URIs may be unknown).
fn module_fingerprint(n: Node<'_, '_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    n.document().input_text().hash(&mut hasher);
    hasher.finish()
}
fn static_eval(n: Node<'_, '_>, parsed: &Expr) -> Result<xpath::Value<'static>, Diagnostic> {
    let mut variables = STATIC_VARIABLES.with(|v| v.borrow().clone());
    // Variables from other modules are visible early (an import can precede the include that
    // declares them); within one module they stay subject to declaration order.
    let module = module_fingerprint(n);
    let scanning = PRESCANNING.with(std::cell::Cell::get);
    let at = n.range().start;
    PRESCANNED.with(|found| {
        for (name, declared_in, position, value) in found.borrow().iter() {
            // Within a module a variable is visible only after its declaration.
            let visible = scanning || *declared_in != module || *position < at;
            if visible && variables.get(name).is_none() {
                variables.insert(name.clone(), value.clone());
            }
        }
    });
    let mut budget = xpath::Budget::new(crate::Limits::default());
    let focus = xpath::Focus {
        item: xpath::Item::Absent,
        position: 0,
        size: 0,
    };
    xpath::eval(parsed, &focus, &variables, &mut budget, 0, false).map_err(|mut e| {
        let pos = n.document().text_pos_at(n.range().start);
        e.phase = "compile";
        e.line = pos.row;
        e.column = pos.col;
        e
    })
}
/// Shadow attributes: `_name="{static-expression}"` on an XSLT element supplies `name` at
/// compile time. They are evaluated in document order against the static parameters and
/// variables declared so far, then written back into the source text so the ordinary
/// attribute readers see them.
/// Evaluate the shadow attributes of one XSLT element into source edits: `_name="{avt}"` becomes
/// `name="value"`, replacing any plain attribute of the same name. Returns a replaced `select`.
fn collect_shadows(
    element: Node<'_, '_>,
    edits: &mut Vec<(std::ops::Range<usize>, String)>,
) -> Result<Option<String>, Diagnostic> {
    let mut replaced_select = None;
    if element.tag_name().namespace() != Some(XSL) {
        return Ok(None);
    }
    for attribute in element.attributes() {
        let name = attribute.name();
        if attribute.namespace().is_some() || !name.starts_with('_') || name.len() < 2 {
            continue;
        }
        let mut value = String::new();
        for part in xpath::with_static_context(|| avt(element, attribute.value()))? {
            // Like any attribute value template: atomize each item and join with spaces.
            let result = static_eval(element, &part)?;
            let text = result
                .iter()
                .map(|item| xpath::atomize(item).string())
                .collect::<Vec<_>>()
                .join(" ");
            value.push_str(&text);
        }
        if &name[1..] == "select" {
            replaced_select = Some(value.clone());
        }
        let escaped = value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;");
        // The shadow attribute wins over a plain attribute of the same name.
        if let Some(plain) = element
            .attributes()
            .find(|a| a.namespace().is_none() && a.name() == &name[1..])
        {
            edits.push((plain.range(), String::new()));
        }
        edits.push((attribute.range(), format!("{}=\"{escaped}\"", &name[1..])));
    }
    Ok(replaced_select)
}
#[inline(never)]
fn expand_shadow_attributes(source: &str) -> Result<std::borrow::Cow<'_, str>, Diagnostic> {
    let candidate = source
        .as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_whitespace() && w[1] == b'_' && w[2].is_ascii_alphabetic());
    if !candidate {
        return Ok(source.into());
    }
    let doc = crate::parse(source, "compile")?;
    let root = doc.root_element();
    if root.tag_name().namespace() != Some(XSL) {
        return Ok(source.into());
    }
    let mut edits: Vec<(std::ops::Range<usize>, String)> = vec![];
    // The root element can carry shadow attributes too (for example `_package-version`).
    collect_shadows(root, &mut edits)?;
    for top in root.children().filter(|c| c.is_element()) {
        let mut replaced_select = None;
        for element in top.descendants().filter(|d| d.is_element()) {
            let select = collect_shadows(element, &mut edits)?;
            if element == top {
                replaced_select = select;
            }
        }
        // A static parameter or variable becomes visible to the declarations after it.
        let is_static = top.tag_name().namespace() == Some(XSL)
            && matches!(top.tag_name().name(), "param" | "variable")
            && top
                .attribute("static")
                .is_some_and(|v| matches!(v.trim(), "yes" | "true" | "1"));
        if is_static && let Some(name) = top.attribute("name") {
            let name = component_name(top, name)?;
            let supplied = (top.tag_name().name() == "param")
                .then(|| STATIC_OVERRIDES.with(|o| o.borrow().get(&name).cloned()))
                .flatten();
            let select = replaced_select.or_else(|| top.attribute("select").map(str::to_owned));
            let value = match (supplied, select) {
                (Some(value), _) => value,
                (None, Some(select)) => static_value(top, &select)?,
                (None, None) => vec![xpath::Item::String(String::new())],
            };
            STATIC_VARIABLES.with(|v| v.borrow_mut().insert(name, value));
        }
    }
    if edits.is_empty() {
        return Ok(source.into());
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = source.to_owned();
    for (range, replacement) in edits {
        text.replace_range(range, &replacement);
    }
    Ok(text.into())
}
/// Evaluate static `xsl:param`/`xsl:variable` declarations in document order across modules
/// before the real compile. XSLT processes `xsl:import` where it appears, so a module imported
/// after an `xsl:include` can use that module's static variables in `use-when`; the compile
/// itself hoists imports and would not see them yet.
#[inline(never)]
fn prescan_static(
    root: Node<'_, '_>,
    resolver: Option<Resolver<'_>>,
    depth: usize,
) -> Result<(), Diagnostic> {
    if depth > 16 {
        return Ok(());
    }
    for n in root.children().filter(|c| c.is_element()) {
        if n.tag_name().namespace() != Some(XSL) {
            continue;
        }
        match n.tag_name().name() {
            "import" | "include" => {
                let (Some(href), Some(resolver)) = (n.attribute("href"), resolver) else {
                    continue;
                };
                let module_uri =
                    crate::uri_resolution::resolve(href, stylesheet_base_uri(n).as_deref()).ok();
                // Problems loading a module are reported by the real compile.
                let Ok(text) = resolver(module_uri.as_deref().unwrap_or(href)) else {
                    continue;
                };
                let Ok(text) = expand_shadow_attributes(&text).map(std::borrow::Cow::into_owned)
                else {
                    continue;
                };
                let Ok(doc) = crate::parse(&text, "compile") else {
                    continue;
                };
                with_module_base(module_uri, || {
                    prescan_static(doc.root_element(), Some(resolver), depth + 1)
                })?;
            }
            "param" | "variable"
                if n.attribute("static")
                    .is_some_and(|v| matches!(v.trim(), "yes" | "true" | "1")) =>
            {
                if use_when_excludes(n).unwrap_or(true) {
                    continue;
                }
                let Some(name) = n
                    .attribute("name")
                    .and_then(|name| component_name(n, name).ok())
                else {
                    continue;
                };
                let supplied = (n.tag_name().name() == "param")
                    .then(|| STATIC_OVERRIDES.with(|o| o.borrow().get(&name).cloned()))
                    .flatten();
                let value = match (supplied, n.attribute("select")) {
                    (Some(value), _) => value,
                    (None, Some(select)) => match static_value(n, select) {
                        Ok(value) => value,
                        // The real compile reports the error with its own position.
                        Err(_) => continue,
                    },
                    (None, None) => vec![xpath::Item::String(String::new())],
                };
                let module = module_fingerprint(n);
                let position = n.range().start;
                PRESCANNED.with(|found| found.borrow_mut().push((name, module, position, value)));
            }
            _ => {}
        }
    }
    Ok(())
}
/// Whether a `use-when` condition on this element excludes it.
/// An ignored `xsl:fallback` is never compiled, but its `use-when` conditions are still
/// evaluated, and an XSLT-namespaced attribute on an XSLT element is still an error.
#[inline(never)]
fn check_ignored_fallback(fallback: Node<'_, '_>) -> Result<(), Diagnostic> {
    for element in fallback.descendants().filter(|d| d.is_element()) {
        if element.tag_name().namespace() == Some(XSL)
            && element.attributes().any(|a| a.namespace() == Some(XSL))
        {
            return Err(static_error(
                element,
                "XTSE0090",
                "an XSLT element cannot carry an XSLT-namespaced attribute",
            ));
        }
        use_when_excludes(element)?;
    }
    Ok(())
}
fn use_when_excludes(n: Node<'_, '_>) -> Result<bool, Diagnostic> {
    let condition = if n.tag_name().namespace() == Some(XSL) {
        // `attribute(name)` ignores namespaces, so pick the unprefixed one explicitly.
        n.attributes()
            .find(|a| a.namespace().is_none() && a.name() == "use-when")
            .map(|a| a.value())
    } else {
        n.attribute((XSL, "use-when"))
    };
    let Some(condition) = condition else {
        return Ok(false);
    };
    Ok(!xpath::boolean(&static_value(n, condition)?)?)
}
fn avt(n: Node<'_, '_>, value: &str) -> Result<Vec<Expr>, Diagnostic> {
    let mut parts = vec![];
    let mut text = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            if chars.peek() == Some(&'{') {
                chars.next();
                text.push('{');
                continue;
            }
            if !text.is_empty() {
                parts.push(Expr::String(std::mem::take(&mut text)));
            }
            let mut expression = String::new();
            let mut quote = None;
            let mut uri = false;
            let mut comments = 0usize;
            let mut nested = 0usize;
            let mut closed = false;
            while let Some(c) = chars.next() {
                if comments > 0 {
                    expression.push(c);
                    if c == '(' && chars.peek() == Some(&':') {
                        expression.push(chars.next().unwrap());
                        comments += 1;
                        if comments > 128 {
                            return Err(static_error(
                                n,
                                "XPST0003",
                                "XPath comment nesting limit exceeded",
                            ));
                        }
                    } else if c == ':' && chars.peek() == Some(&')') {
                        expression.push(chars.next().unwrap());
                        comments -= 1;
                    }
                } else if uri {
                    expression.push(c);
                    if c == '}' {
                        uri = false;
                    }
                } else if let Some(q) = quote {
                    expression.push(c);
                    if c == q {
                        quote = None;
                    }
                } else if c == '(' && chars.peek() == Some(&':') {
                    expression.push(c);
                    expression.push(chars.next().unwrap());
                    comments = 1;
                } else if c == '\'' || c == '"' {
                    quote = Some(c);
                    expression.push(c);
                } else if c == '}' && nested == 0 {
                    closed = true;
                    break;
                } else if c == '}' {
                    nested -= 1;
                    expression.push(c);
                } else if c == '{' && expression.ends_with('Q') {
                    uri = true;
                    expression.push(c);
                } else if c == '{' && xslt_version(n) >= 3 {
                    // Braces of maps, inline functions and the like belong to the expression.
                    nested += 1;
                    expression.push(c);
                } else if c == '{' {
                    return Err(static_error(n, "XTSE0350", "unexpected opening AVT brace"));
                } else {
                    expression.push(c);
                }
            }
            if comments > 0 {
                return Err(static_error(n, "XPST0003", "unterminated XPath comment"));
            }
            if !closed {
                return Err(static_error(
                    n,
                    "XTSE0350",
                    "unclosed attribute value template",
                ));
            }
            let optional = n.document().root_element().attribute("version") == Some("3.0");
            parts.push(first_item_in_compat_mode(
                n,
                self::expression(n, &expression, optional)?,
            ));
        } else if c == '}' {
            if chars.next() != Some('}') {
                return Err(static_error(n, "XTSE0370", "unescaped closing AVT brace"));
            }
            text.push('}');
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        parts.push(Expr::String(text));
    }
    Ok(parts)
}
fn computed_name(n: Node<'_, '_>) -> Result<ComputedName, Diagnostic> {
    let mut bindings = namespaces(n);
    if let Some(uri) = n.lookup_namespace_uri(None) {
        bindings.insert(String::new(), uri.into());
    }
    Ok(ComputedName {
        parts: avt(n, required(n, "name")?)?,
        namespace: n.attribute("namespace").map(|s| avt(n, s)).transpose()?,
        bindings,
    })
}
fn content(n: Node<'_, '_>, depth: usize) -> Result<Content, Diagnostic> {
    let separator = avt(n, unqualified_attribute(n, "separator").unwrap_or(" "))?;
    if let Some(s) = unqualified_attribute(n, "select") {
        empty(n)?;
        Ok(Content::Select(expr(n, s)?, separator))
    } else {
        let separator = avt(
            n,
            unqualified_attribute(n, "separator").unwrap_or(
                if matches!(n.tag_name().name(), "attribute" | "value-of") {
                    ""
                } else {
                    " "
                },
            ),
        )?;
        Ok(Content::Body(body(n, depth, false)?, separator))
    }
}
thread_local! {
    static HOISTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// `xsl:iterate` parameters and `xsl:next-iteration` arguments may be given as a sequence
/// constructor. Evaluate each such body into a hidden local variable ahead of the instruction and
/// let the parameter select that variable, so the runtime only ever evaluates `select`.
fn hoist_body_bindings(params: &mut [Binding], out: &mut Vec<Instruction>) {
    for param in params.iter_mut() {
        if matches!(param.value, BindingValue::Select(_)) {
            continue;
        }
        let id = HOISTED.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        let name = format!("\0hoisted-{id}");
        let value = std::mem::replace(
            &mut param.value,
            BindingValue::Select(Expr::Variable(name.clone())),
        );
        out.push(Instruction::Bind(Binding {
            base_uri: None,
            name,
            value,
            parameter: false,
            required: false,
            implicit_required: false,
            tunnel: false,
            ty: param.ty.clone(),
        }));
    }
}
fn with_params(
    n: Node<'_, '_>,
    depth: usize,
    allow_sort: bool,
) -> Result<Vec<Binding>, Diagnostic> {
    let mut params = vec![];
    for c in n.children() {
        if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
            return Err(error(c, "unexpected template invocation text"));
        }
        if !c.is_element() {
            continue;
        }
        if allow_sort && c.tag_name().namespace() == Some(XSL) && c.tag_name().name() == "sort" {
            continue;
        }
        if c.tag_name().namespace() != Some(XSL) || c.tag_name().name() != "with-param" {
            return Err(static_error(c, "XTSE0010", "expected with-param"));
        }
        let b = binding(c, true, depth)?;
        if params.iter().any(|p: &Binding| p.name == b.name) {
            let mut e = error(c, "duplicate with-param");
            e.code = "XTSE0670".into();
            return Err(e);
        }
        params.push(b);
    }
    Ok(params)
}
/// `xsl:merge`: tag every source item with its source, name and merge keys, stably sort by the
/// keys (the sources are already ordered, so this merges them), and run the action once per run of
/// equal keys. `current-merge-group()` reads the tagged group members.
#[inline(never)]
fn compile_merge(n: Node<'_, '_>, depth: usize) -> Result<Instruction, Diagnostic> {
    attrs(n, &[])?;
    let mut sources = vec![];
    let mut action = None;
    for c in n.children() {
        if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
            return Err(static_error(c, "XTSE0010", "unexpected text in xsl:merge"));
        }
        if !c.is_element() {
            continue;
        }
        if c.tag_name().namespace() != Some(XSL) {
            return Err(static_error(
                c,
                "XTSE0010",
                "unexpected element in xsl:merge",
            ));
        }
        match c.tag_name().name() {
            "merge-source" if action.is_none() => sources.push(c),
            "merge-action" if action.is_none() && !sources.is_empty() => action = Some(c),
            "fallback" if action.is_some() => {}
            _ => {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "xsl:merge requires xsl:merge-source elements followed by one xsl:merge-action",
                ));
            }
        }
    }
    let action = action
        .ok_or_else(|| static_error(n, "XTSE0010", "xsl:merge requires an xsl:merge-action"))?;
    attrs(action, &[])?;
    let string = |text: &str| Expr::String(text.into());
    let lookup = |base: Expr, key: Expr| Expr::Lookup(Box::new(base), Some(Box::new(key)));
    let mut tagged = vec![];
    let mut key_count = None;
    let mut sort_keys: Vec<Sort> = vec![];
    let mut key_settings: Vec<Vec<String>> = vec![];
    let mut settings_conflict = false;
    for (index, source) in sources.iter().enumerate() {
        attrs(
            *source,
            &[
                "name",
                "for-each-item",
                "for-each-source",
                "select",
                "streamable",
                "use-accumulators",
                "sort-before-merge",
                "validation",
                "type",
            ],
        )?;
        boolean_attribute(*source, "sort-before-merge", false)?;
        if let Some(name) = source.attribute("name")
            && !crate::qname::xml_ncname(name.trim())
        {
            return Err(static_error(
                *source,
                "XTSE0020",
                "xsl:merge-source name must be an NCName",
            ));
        }
        boolean_attribute(*source, "streamable", false)?;
        if source.attribute("for-each-item").is_some()
            && source.attribute("for-each-source").is_some()
        {
            return Err(static_error(
                *source,
                "XTSE3195",
                "for-each-item and for-each-source are mutually exclusive",
            ));
        }
        let mut select = expr(*source, required(*source, "select")?)?;
        if let Some(each) = source.attribute("for-each-item") {
            select = Expr::Binary("!".into(), Box::new(expr(*source, each)?), Box::new(select));
        } else if let Some(each) = source.attribute("for-each-source") {
            // Each URI is loaded as a document that becomes the focus for `select`.
            let load = Expr::LookupContext(
                Box::new(Expr::Call("doc".into(), vec![Expr::Context])),
                namespaces(*source).clone(),
            );
            select = Expr::Binary(
                "!".into(),
                Box::new(expr(*source, each)?),
                Box::new(Expr::Binary("!".into(), Box::new(load), Box::new(select))),
            );
        }
        let mut keys = vec![];
        for c in source.children() {
            if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "unexpected text in xsl:merge-source",
                ));
            }
            if !c.is_element() {
                continue;
            }
            if !(c.tag_name().namespace() == Some(XSL) && c.tag_name().name() == "merge-key") {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "xsl:merge-source may contain only xsl:merge-key",
                ));
            }
            // Numeric keys are converted so integers and untyped values group together; other
            // keys keep their types (untyped values already compare as strings when grouping).
            // A key may also be a sequence constructor instead of a select attribute.
            let has_content = c
                .children()
                .any(|n| n.is_element() || n.is_text() && !xml_space(n.text().unwrap_or_default()));
            let key = if c.attribute("select").is_none() && has_content {
                context_function_call(body(c, 1, false)?)
            } else {
                if has_content {
                    return Err(static_error(
                        c,
                        "XTSE3200",
                        "xsl:merge-key with a select attribute must be empty",
                    ));
                }
                expr(c, required(c, "select")?)?
            };
            let settings: Vec<String> = ["order", "data-type", "lang", "collation", "case-order"]
                .iter()
                .map(|name| c.attribute(*name).unwrap_or("").trim().to_owned())
                .collect();
            if index == 0 {
                key_settings.push(settings);
            } else if let Some(first) = key_settings.get(keys.len()) {
                // Literal settings must agree across sources (XTDE2210); values that are
                // attribute value templates are not compared.
                if first
                    .iter()
                    .zip(&settings)
                    .any(|(a, b)| a != b && !a.contains('{') && !b.contains('{'))
                {
                    settings_conflict = true;
                }
            }
            keys.push(match c.attribute("data-type").map(str::trim) {
                Some("number") => Expr::Call("number".into(), vec![key]),
                _ => key,
            });
            if index == 0 {
                // The first source decides ordering; the others must agree on the number of keys.
                let position = keys.len() as i64;
                sort_keys.push(sort_key(
                    c,
                    Some(lookup(
                        lookup(Expr::Context, string("k")),
                        Expr::Number(crate::number::Number::Integer(position.into())),
                    )),
                    false,
                    &[
                        "select",
                        "data-type",
                        "order",
                        "case-order",
                        "lang",
                        "collation",
                    ],
                )?);
            } else {
                attrs(
                    c,
                    &[
                        "select",
                        "data-type",
                        "order",
                        "case-order",
                        "lang",
                        "collation",
                    ],
                )?;
            }
        }
        if keys.is_empty() {
            return Err(static_error(
                *source,
                "XTSE0010",
                "every xsl:merge-source needs at least one xsl:merge-key element",
            ));
        }
        if key_count.is_some_and(|count| count != keys.len()) {
            return Err(static_error(
                *source,
                "XTSE2200",
                "every xsl:merge-source needs the same number of xsl:merge-key elements",
            ));
        }
        key_count = Some(keys.len());
        if let Some(name) = source.attribute("name")
            && sources[..index]
                .iter()
                .any(|earlier| earlier.attribute("name").map(str::trim) == Some(name.trim()))
        {
            return Err(static_error(
                *source,
                "XTSE3190",
                "xsl:merge-source names must be unique",
            ));
        }
        let name = match source.attribute("name") {
            Some(name) => string(name),
            None => Expr::Sequence(vec![]),
        };
        let entry = Expr::MapConstructor(vec![
            (string("name"), name),
            (
                string("names"),
                Expr::Sequence(
                    sources
                        .iter()
                        .filter_map(|s| s.attribute("name").map(string))
                        .collect(),
                ),
            ),
            (string("item"), Expr::Context),
            (string("k"), Expr::ArraySquare(keys)),
        ]);
        tagged.push(Expr::Binary("!".into(), Box::new(select), Box::new(entry)));
    }
    let merged = if settings_conflict {
        Expr::Call(
            "error".into(),
            vec![Expr::Call(
                "QName".into(),
                vec![
                    Expr::String("http://www.w3.org/2005/xqt-errors".into()),
                    Expr::String("XTDE2210".into()),
                ],
            )],
        )
    } else {
        Expr::Sorted(Box::new(Expr::Sequence(tagged)), sort_keys)
    };
    Ok(Instruction::ForEachGroup(
        merged,
        Grouping::Adjacent(
            lookup(Expr::Context, string("k")),
            true,
            crate::collation::Collation::Codepoint,
        ),
        vec![],
        body(action, depth + 1, false)?,
    ))
}
thread_local! {
    /// Functions synthesized from sort keys and keys given as sequence constructors.
    static SORT_KEY_FUNCTIONS: std::cell::RefCell<Vec<((String, usize), xpath::UserFunction)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
/// Compile an `xsl:sort` key given as content into a one-argument function that runs the content
/// with its argument as the context item, and return the call. The content cannot see local
/// variables of the enclosing template, only globals.
fn sort_key_function(c: Node<'_, '_>) -> Result<Option<Expr>, Diagnostic> {
    let has_content = c
        .children()
        .any(|n| n.is_element() || n.is_text() && !xml_space(n.text().unwrap_or_default()));
    if !has_content {
        return Ok(None);
    }
    Ok(Some(context_function_call(body(c, 1, false)?)))
}
/// Turn a sequence constructor that needs the context item into a call of a synthesized
/// one-argument function: `f(.)` runs the content with `.` as its context item.
fn context_function_call(content: Vec<Instruction>) -> Expr {
    context_function_call_with(content, &[])
}
/// Like `context_function_call`, with further variables passed by name as extra arguments.
fn context_function_call_with(content: Vec<Instruction>, variables: &[&str]) -> Expr {
    let name = SORT_KEY_FUNCTIONS
        .with(|list| format!("Q{{urn:rust-xslt:context}}f{}", list.borrow().len()));
    let wrapped = vec![Instruction::ForEach(
        Expr::Variable("item".into()),
        vec![],
        content,
    )];
    let mut params: Vec<(String, Option<crate::seqtype::SequenceType>)> =
        vec![("item".into(), None)];
    let mut args = vec![Expr::Context];
    for variable in variables {
        params.push(((*variable).to_owned(), None));
        args.push(Expr::Variable((*variable).to_owned()));
    }
    SORT_KEY_FUNCTIONS.with(|list| {
        list.borrow_mut().push((
            (name.clone(), params.len()),
            xpath::UserFunction {
                params,
                body: xpath::UserFunctionBody::Constructor(wrapped),
                result: None,
                dynamic_visible: false,
                is_abstract: false,
            },
        ));
    });
    Expr::Call(name, args)
}
/// Parse the sorting properties of an `xsl:sort` or `xsl:merge-key` element. `select`
/// overrides the key expression when the caller has already compiled it.
fn sort_key(
    c: Node<'_, '_>,
    select: Option<Expr>,
    first: bool,
    allowed: &[&str],
) -> Result<Sort, Diagnostic> {
    attrs(c, allowed)?;
    if let Some(value) = c.attribute("lang")
        && !value.contains(['{', '}'])
        && crate::string_type::StringType::Language
            .cast(value)
            .is_err()
    {
        return Err(static_error(c, "XTSE0020", "invalid sort language"));
    }
    // A sort key may be given as a sequence constructor instead of a select attribute.
    let content_key = if select.is_some() {
        // The caller compiled the key itself (xsl:merge-key), content included.
        None
    } else if c.attribute("select").is_none() {
        sort_key_function(c)?
    } else {
        empty(c)?;
        None
    };
    if c.attribute("stable").is_some() && !first {
        return Err(static_error(
            c,
            "XTSE1017",
            "stable is permitted only on the first sort key",
        ));
    }
    let dynamic_attr = |name: &str| -> Result<Option<Vec<Expr>>, Diagnostic> {
        match c.attribute(name) {
            Some(v) if v.contains(['{', '}']) => avt(c, v).map(Some),
            _ => Ok(None),
        }
    };
    let dynamic = DynamicSort {
        stable: dynamic_attr("stable")?,
        data_type: dynamic_attr("data-type")?,
        order: dynamic_attr("order")?,
        case_order: dynamic_attr("case-order")?,
        collation: dynamic_attr("collation")?,
        lang: dynamic_attr("lang")?,
    };
    let numeric = match c.attribute("data-type").unwrap_or("text") {
        _ if dynamic.data_type.is_some() => false,
        "text" => false,
        "number" => true,
        _ => return Err(error(c, "unsupported sort data-type")),
    };
    let descending = match c.attribute("order").unwrap_or("ascending") {
        _ if dynamic.order.is_some() => false,
        "ascending" => false,
        "descending" => true,
        _ => return Err(error(c, "unsupported sort order")),
    };
    let case_order = if dynamic.case_order.is_some() {
        ""
    } else {
        c.attribute("case-order").unwrap_or("")
    };
    if !["", "upper-first", "lower-first"].contains(&case_order) {
        return Err(error(c, "unsupported case-order"));
    }
    let collation = match c.attribute("collation") {
        Some(uri) if dynamic.collation.is_none() => Some(
            crate::collation::Collation::parse(uri.trim()).map_err(|mut e| {
                e.code = "XTDE1035".into();
                e.phase = "compile";
                e
            })?,
        ),
        None => match default_collation(c) {
            Some(uri) => Some(crate::collation::Collation::parse(&uri)?),
            None => None,
        },
        _ => None,
    };
    if dynamic.stable.is_none() {
        boolean_attribute(c, "stable", true)?;
    }
    Ok(Sort {
        select: match (select, content_key) {
            (Some(select), _) => select,
            (None, Some(call)) => call,
            (None, None) => expr(c, c.attribute("select").unwrap_or("."))?,
        },
        numeric,
        typed: c.attribute("data-type").is_none(),
        descending,
        case_order: case_order.into(),
        collation,
        dynamic,
    })
}
fn sorts(n: Node<'_, '_>) -> Result<Vec<Sort>, Diagnostic> {
    let mut keys = vec![];
    let mut content = false;
    for c in n.children() {
        if c.is_element() && c.tag_name().namespace() == Some(XSL) && c.tag_name().name() == "sort"
        {
            if content {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "sort keys must precede the instruction body",
                ));
            }
            keys.push(sort_key(
                c,
                None,
                keys.is_empty(),
                &[
                    "select",
                    "data-type",
                    "order",
                    "case-order",
                    "lang",
                    "collation",
                    "stable",
                ],
            )?);
        } else if c.is_element() || c.is_text() && !xml_space(c.text().unwrap_or_default()) {
            if n.tag_name().name() == "apply-templates"
                && !(c.is_element()
                    && c.tag_name().namespace() == Some(XSL)
                    && c.tag_name().name() == "with-param")
            {
                return Err(static_error(
                    c,
                    "XTSE0010",
                    "apply-templates requires sort or with-param children",
                ));
            }
            // xsl:with-param may be interleaved with xsl:sort inside xsl:apply-templates.
            let parameter = n.tag_name().name() == "apply-templates"
                && c.is_element()
                && c.tag_name().namespace() == Some(XSL)
                && c.tag_name().name() == "with-param";
            if !parameter {
                content = true;
            }
        }
    }
    Ok(keys)
}
fn extension_uris(n: Node<'_, '_>) -> Result<BTreeSet<String>, Diagnostic> {
    let mut uris = BTreeSet::new();
    for ancestor in n.ancestors().filter(|node| node.is_element()) {
        let value = if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("extension-element-prefixes")
        } else {
            ancestor.attribute((XSL, "extension-element-prefixes"))
        };
        for prefix in value.unwrap_or("").split_whitespace() {
            let prefix = if prefix == "#default" {
                None
            } else {
                Some(prefix)
            };
            let uri = ancestor.lookup_namespace_uri(prefix).ok_or_else(|| {
                static_error(
                    ancestor,
                    "XTSE1430",
                    "undeclared extension-element-prefixes prefix",
                )
            })?;
            uris.insert(uri.to_owned());
        }
    }
    Ok(uris)
}

fn excluded_uris(n: Node<'_, '_>) -> Result<BTreeSet<String>, Diagnostic> {
    let mut uris = extension_uris(n)?;
    for ancestor in n.ancestors().filter(|n| n.is_element()) {
        let value = if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("exclude-result-prefixes")
        } else {
            ancestor.attribute((XSL, "exclude-result-prefixes"))
        };
        for token in value.unwrap_or("").split_whitespace() {
            if token == "#all" {
                uris.extend(ancestor.namespaces().map(|ns| ns.uri().to_owned()));
            } else {
                let prefix = if token == "#default" {
                    None
                } else {
                    Some(token)
                };
                let uri = ancestor.lookup_namespace_uri(prefix).ok_or_else(|| {
                    let mut e = error(ancestor, "undeclared exclude-result-prefixes prefix");
                    e.code = if prefix.is_none() {
                        "XTSE0809"
                    } else {
                        "XTSE0808"
                    }
                    .into();
                    e
                })?;
                uris.insert(uri.into());
            }
        }
    }
    Ok(uris)
}
fn space_rules(n: Node<'_, '_>, strip: bool) -> Result<Vec<crate::whitespace::Rule>, Diagnostic> {
    attrs(n, &["elements"])?;
    empty(n)?;
    let mut rules = vec![];
    for token in required(n, "elements")?.split_whitespace() {
        let (uri, local, specificity) = if token == "*" {
            (None, None, 0)
        } else if let Some(prefix) = token.strip_suffix(":*") {
            let uri = n
                .lookup_namespace_uri(Some(prefix))
                .ok_or_else(|| error(n, "unbound whitespace-rule prefix"))?;
            (Some(uri.into()), None, 1)
        } else {
            let e = expr(n, token)?.unwrapped();
            let Expr::Path(base, steps) = e else {
                return Err(error(n, "invalid whitespace-rule name"));
            };
            if steps.len() != 1
                || !matches!(*base, Expr::Context)
                || !matches!(steps[0].axis, xpath::Axis::Child)
                || !steps[0].predicates.is_empty()
            {
                return Err(error(n, "invalid whitespace-rule name"));
            }
            let xpath::Test::Name(name) = &steps[0].test else {
                return Err(error(n, "invalid whitespace-rule name"));
            };
            (
                Some(name.uri.clone().unwrap_or_default()),
                Some(name.local.clone()),
                2,
            )
        };
        rules.push(crate::whitespace::Rule {
            uri,
            local,
            specificity,
            strip,
        });
    }
    if rules.is_empty() {
        return Err(error(n, "empty whitespace-rule list"));
    }
    Ok(rules)
}
/// Whether an `xsl:param` or `xsl:context-item` element follows this node among its siblings.
fn declarations_follow(node: Node<'_, '_>) -> bool {
    node.next_siblings().skip(1).any(|s| {
        s.is_element()
            && s.tag_name().namespace() == Some(XSL)
            && matches!(s.tag_name().name(), "param" | "context-item")
    })
}
fn body(
    parent: Node<'_, '_>,
    depth: usize,
    skip_params: bool,
) -> Result<Vec<Instruction>, Diagnostic> {
    if depth > 128 {
        return Err(error(parent, "stylesheet nesting limit exceeded"));
    }
    let mut out = vec![];
    for n in parent.children() {
        if n.is_text() {
            let t = n.text().unwrap_or_default();
            // Whitespace before a template's xsl:param/xsl:context-item declarations is not content.
            if skip_params && xml_space(t) && declarations_follow(n) {
                continue;
            }
            if !xml_space(t)
                || parent
                    .ancestors()
                    .filter_map(|n| n.attribute(("http://www.w3.org/XML/1998/namespace", "space")))
                    .next()
                    == Some("preserve")
            {
                out.push(text_instruction(n, t)?);
            }
        } else if n.is_element() {
            if use_when_excludes(n)? {
                continue;
            }
            // xsl:fallback is instantiated only when its parent is an instruction the processor
            // does not know; under any known instruction it does nothing.
            if n.tag_name().namespace() == Some(XSL)
                && n.tag_name().name() == "fallback"
                && parent.tag_name().namespace() == Some(XSL)
            {
                check_ignored_fallback(n)?;
                continue;
            }
            if n.tag_name().namespace() == Some(XSL) {
                match n.tag_name().name() {
                    "param" if skip_params => continue,
                    // Declared by `template_context_item`; anywhere else it is misplaced.
                    "context-item" if skip_params && parent.tag_name().name() == "template" => {
                        continue;
                    }
                    "context-item" => {
                        return Err(static_error(
                            n,
                            "XTSE0010",
                            "xsl:context-item must be the first child of xsl:template",
                        ));
                    }
                    "function" => {
                        return Err(static_error(
                            n,
                            "XTSE0010",
                            "xsl:function must be a top-level declaration",
                        ));
                    }
                    "text" => {
                        attrs(n, &["disable-output-escaping"])?;
                        if n.children().any(|c| c.is_element()) {
                            return Err(static_error(
                                n,
                                "XTSE0010",
                                "xsl:text cannot contain elements",
                            ));
                        }
                        let text: String = n
                            .children()
                            .filter(|c| c.is_text())
                            .filter_map(|c| c.text())
                            .collect();
                        let instruction = text_instruction(n, &text)?;
                        if boolean_attribute(n, "disable-output-escaping", false)? {
                            out.push(Instruction::Unescaped(vec![instruction]));
                        } else {
                            out.push(instruction);
                        }
                    }
                    "value-of" => {
                        attrs(
                            n,
                            &["select", "separator", "version", "disable-output-escaping"],
                        )?;
                        let unescaped = boolean_attribute(n, "disable-output-escaping", false)?;
                        let first = out.len();
                        let own_version = match unqualified_attribute(n, "version") {
                            None => None,
                            Some("1.0") => Some(true),
                            Some("2.0" | "3.0") => Some(false),
                            Some(_) => {
                                return Err(static_error(
                                    n,
                                    "XTSE0110",
                                    "unsupported local version",
                                ));
                            }
                        };
                        // A version on an enclosing element below the stylesheet applies too.
                        let local_backwards =
                            own_version.or_else(|| local_compat_mode(n).map(|mode| mode == "1"));
                        if let Some(select) = unqualified_attribute(n, "select") {
                            sequence_select_content(n).map_err(|mut error| {
                                error.code = "XTSE0870".into();
                                error
                            })?;
                            out.push(Instruction::Value(
                                expr(n, select)?,
                                unqualified_attribute(n, "separator")
                                    .map(|s| avt(n, s))
                                    .transpose()?,
                                local_backwards,
                            ));
                        } else {
                            if local_backwards.is_some() {
                                return Err(error(
                                    n,
                                    "local version on value-of with content is unsupported",
                                ));
                            }
                            out.push(Instruction::ValueBody(content(n, depth + 1)?));
                        }
                        if unescaped {
                            let wrapped = out.split_off(first);
                            out.push(Instruction::Unescaped(wrapped));
                        }
                    }
                    "apply-templates" => {
                        attrs(n, &["select", "mode"])?;
                        let sorts = sorts(n)?;
                        let value = if let Some(s) = unqualified_attribute(n, "select") {
                            expr(n, s)?
                        } else {
                            Expr::ImplicitChildren(Box::new(expr(n, "node()")?))
                        };
                        out.push(Instruction::Apply(
                            value,
                            mode(
                                n,
                                unqualified_attribute(n, "mode").unwrap_or("#default"),
                                true,
                            )?,
                            sorts,
                            with_params(n, depth, true)?,
                        ));
                    }
                    "param" | "on-completion"
                        if parent.tag_name().namespace() == Some(XSL)
                            && parent.tag_name().name() == "iterate" =>
                    {
                        continue;
                    }
                    "catch"
                        if parent.tag_name().namespace() == Some(XSL)
                            && parent.tag_name().name() == "try" =>
                    {
                        continue;
                    }
                    "sort"
                        if parent.tag_name().namespace() == Some(XSL)
                            && matches!(
                                parent.tag_name().name(),
                                "for-each" | "for-each-group" | "perform-sort"
                            ) =>
                    {
                        continue;
                    }
                    "element" => {
                        attrs(
                            n,
                            &[
                                "name",
                                "namespace",
                                "inherit-namespaces",
                                "use-attribute-sets",
                            ],
                        )?;
                        let mut inner = body(n, depth + 1, false)?;
                        if let Some(sets) = n.attribute("use-attribute-sets") {
                            inner.insert(0, Instruction::UseSets(set_names(n, sets)?));
                        }
                        out.push(Instruction::ComputedElement(
                            computed_name(n)?,
                            boolean_attribute(n, "inherit-namespaces", true)?,
                            inner,
                        ));
                    }
                    "attribute" => {
                        attrs(n, &["name", "namespace", "select", "separator"])?;
                        out.push(Instruction::Attribute(
                            computed_name(n)?,
                            content(n, depth + 1)?,
                        ));
                    }
                    "comment" => {
                        attrs(n, &["select"])?;
                        out.push(Instruction::Comment(content(n, depth + 1)?));
                    }
                    "map" => {
                        for name in ["on-duplicates", "use-attribute-sets"] {
                            if n.attributes()
                                .any(|a| a.namespace().is_none() && a.name() == name)
                            {
                                return Err(static_error(
                                    n,
                                    "XTSE0090",
                                    format!("invalid attribute on xsl:map: {name}"),
                                ));
                            }
                        }
                        attrs(n, &[])?;
                        out.push(Instruction::Map(body(n, depth + 1, false)?));
                    }
                    "map-entry" => match map_entry_expr(n, depth) {
                        Ok(expression) => out.push(Instruction::Sequence(expression)),
                        Err(error)
                            if error.code == "RUST_XSLT_UNSUPPORTED"
                                && unqualified_attribute(n, "select").is_none() =>
                        {
                            out.push(Instruction::MapEntry {
                                key: expr(n, required(n, "key")?)?,
                                body: body(n, depth + 1, false)?,
                            });
                        }
                        Err(error) => return Err(error),
                    },
                    "evaluate" => {
                        attrs(
                            n,
                            &[
                                "xpath",
                                "as",
                                "context-item",
                                "namespace-context",
                                "schema-aware",
                                "base-uri",
                                "with-params",
                                "static",
                            ],
                        )?;
                        if let Some(value) = n.attribute("schema-aware")
                            && !value.contains(['{', '}'])
                        {
                            boolean_value(n, Some(value), false)?;
                        }
                        let mut params = vec![];
                        let mut constructed_params = vec![];
                        for c in n.children() {
                            if c.is_element() && use_when_excludes(c)? {
                                continue;
                            }
                            if c.is_element()
                                && c.tag_name().namespace() == Some(XSL)
                                && c.tag_name().name() == "fallback"
                            {
                                continue;
                            }
                            if c.is_element()
                                && c.tag_name().namespace() == Some(XSL)
                                && c.tag_name().name() == "with-param"
                            {
                                let mut b = binding(c, true, depth)?;
                                if b.tunnel {
                                    return Err(static_error(
                                        c,
                                        "XTSE0020",
                                        "xsl:evaluate parameters cannot be tunnel parameters",
                                    ));
                                }
                                if params.iter().any(|(name, _, _)| *name == b.name) {
                                    return Err(static_error(
                                        c,
                                        "XTSE0670",
                                        "duplicate xsl:evaluate parameter",
                                    ));
                                }
                                if matches!(b.value, BindingValue::Select(_)) {
                                    let BindingValue::Select(e) = b.value else {
                                        unreachable!()
                                    };
                                    params.push((b.name, e, b.ty));
                                } else {
                                    let name = std::mem::replace(
                                        &mut b.name,
                                        format!(
                                            "\u{0}evaluate-param:{}:{}",
                                            n.range().start,
                                            constructed_params.len()
                                        ),
                                    );
                                    params.push((name, Expr::Variable(b.name.clone()), None));
                                    constructed_params.push(Instruction::Bind(b));
                                }
                            } else if c.is_element()
                                || c.is_text() && !xml_space(c.text().unwrap_or_default())
                            {
                                return Err(static_error(
                                    c,
                                    "XTSE0010",
                                    "unexpected content in xsl:evaluate",
                                ));
                            }
                        }
                        let evaluate = Instruction::Sequence(Expr::Evaluate {
                            xpath: Box::new(expr(n, required(n, "xpath")?)?),
                            context: n
                                .attribute("context-item")
                                .map(|c| expr(n, c).map(Box::new))
                                .transpose()?,
                            namespace_context: n
                                .attribute("namespace-context")
                                .map(|c| expr(n, c).map(Box::new))
                                .transpose()?,
                            schema_aware: n
                                .attribute("schema-aware")
                                .map(|s| avt(n, s))
                                .transpose()?,
                            base_uri: n.attribute("base-uri").map(|s| avt(n, s)).transpose()?,
                            stylesheet_base_uri: stylesheet_base_uri(n),
                            params,
                            result_type: n
                                .attribute("as")
                                .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(n)))
                                .transpose()?,
                            with_params: n
                                .attribute("with-params")
                                .map(|s| expr(n, s).map(Box::new))
                                .transpose()?,
                            namespaces: namespaces(n),
                        });
                        if constructed_params.is_empty() {
                            out.push(evaluate);
                        } else {
                            constructed_params.push(evaluate);
                            out.push(Instruction::If(
                                Expr::Call("true".into(), vec![]),
                                constructed_params,
                            ));
                        }
                    }
                    "perform-sort" => {
                        attrs(n, &["select"])?;
                        let keys = sorts(n)?;
                        if keys.is_empty() {
                            return Err(static_error(
                                n,
                                "XTSE0010",
                                "xsl:perform-sort needs at least one xsl:sort",
                            ));
                        }
                        let source = match n.attribute("select") {
                            Some(s) => {
                                if n.children().any(|c| {
                                    c.is_element()
                                        && !(c.tag_name().namespace() == Some(XSL)
                                            && c.tag_name().name() == "sort")
                                        || c.is_text() && !xml_space(c.text().unwrap_or_default())
                                }) {
                                    return Err(static_error(
                                        n,
                                        "XTSE1040",
                                        "xsl:perform-sort with select cannot have a body",
                                    ));
                                }
                                expr(n, s)?
                            }
                            None => {
                                let content = body(n, depth + 1, false)?;
                                match <[Instruction; 1]>::try_from(content) {
                                    Ok([Instruction::Sequence(e)]) => e,
                                    // Other content runs as a function of the context item.
                                    Ok(single) => context_function_call(single.into()),
                                    Err(many) => context_function_call(many),
                                }
                            }
                        };
                        out.push(Instruction::Sequence(Expr::Sorted(Box::new(source), keys)));
                    }
                    "number" => {
                        attrs(
                            n,
                            &[
                                "value",
                                "select",
                                "level",
                                "count",
                                "from",
                                "format",
                                "lang",
                                "letter-value",
                                "ordinal",
                                "grouping-separator",
                                "grouping-size",
                                "start-at",
                            ],
                        )?;
                        empty(n)?;
                        if let Some(value) = n.attribute("start-at")
                            && !value.contains('{')
                            && !value.contains('}')
                            && crate::numbering::parse_start_at(value).is_err()
                        {
                            return Err(static_error(
                                n,
                                "XTSE0020",
                                "invalid xsl:number start-at list",
                            ));
                        }
                        if n.attribute("value").is_some()
                            && ["select", "level", "count", "from"]
                                .iter()
                                .any(|a| n.attribute(*a).is_some())
                        {
                            return Err(static_error(
                                n,
                                "XTSE0975",
                                "value excludes select, level, count and from",
                            ));
                        }
                        if let Some(value) = n.attribute("lang")
                            && !value.contains('{')
                            && !value.contains('}')
                            && crate::string_type::StringType::Language
                                .cast(value)
                                .is_err()
                        {
                            return Err(static_error(n, "XTSE0020", "invalid xsl:number language"));
                        }
                        if let Some(value) = n.attribute("letter-value")
                            && !value.contains('{')
                            && !value.contains('}')
                            && !matches!(value, "alphabetic" | "traditional")
                        {
                            return Err(static_error(
                                n,
                                "XTSE0020",
                                "invalid xsl:number letter-value",
                            ));
                        }
                        let level = match n.attribute("level").unwrap_or("single") {
                            "single" => NumberLevel::Single,
                            "multiple" => NumberLevel::Multiple,
                            "any" => NumberLevel::Any,
                            _ => return Err(static_error(n, "XTSE0020", "invalid number level")),
                        };
                        let pattern = |name: &str| {
                            n.attribute(name)
                                .map(|p| {
                                    crate::pattern::parse(p, namespaces(n), xslt_version(n))
                                        .map_err(|e| invalid_pattern_code(n, e))
                                })
                                .transpose()
                        };
                        let optional_avt = |name: &str| -> Result<Vec<Expr>, Diagnostic> {
                            n.attribute(name)
                                .map(|v| avt(n, v))
                                .transpose()
                                .map(Option::unwrap_or_default)
                        };
                        out.push(Instruction::Number(Box::new(NumberSpec {
                            value: n
                                .attribute("value")
                                .map(|v| expr(n, v).map(|e| first_item_in_compat_mode(n, e)))
                                .transpose()?,
                            select: n.attribute("select").map(|v| expr(n, v)).transpose()?,
                            level,
                            count: pattern("count")?,
                            from: pattern("from")?,
                            format: match n.attribute("format") {
                                Some(f) => avt(n, f)?,
                                None => vec![Expr::String("1".into())],
                            },
                            ordinal: optional_avt("ordinal")?,
                            lang: n.attribute("lang").map(|value| avt(n, value)).transpose()?,
                            letter_value: n
                                .attribute("letter-value")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            grouping_separator: optional_avt("grouping-separator")?,
                            grouping_size: optional_avt("grouping-size")?,
                            start_at: n
                                .attribute("start-at")
                                .map(|value| avt(n, value))
                                .transpose()?,
                        })));
                    }
                    "result-document" => {
                        attrs(
                            n,
                            &[
                                "href",
                                "format",
                                "method",
                                "omit-xml-declaration",
                                "standalone",
                                "byte-order-mark",
                                "indent",
                                "escape-uri-attributes",
                                "undeclare-prefixes",
                                "include-content-type",
                                "media-type",
                                "encoding",
                                "output-version",
                                "doctype-public",
                                "doctype-system",
                                "cdata-section-elements",
                                "use-character-maps",
                                "html-version",
                                "allow-duplicate-names",
                                "suppress-indentation",
                                "item-separator",
                                "build-tree",
                                "validation",
                                "type",
                            ],
                        )?;
                        let encoding = n
                            .attribute("encoding")
                            .map(|value| avt(n, value))
                            .transpose()?;
                        if let Some(version) = n.attribute("html-version")
                            && !version.contains('{')
                            && version.trim().parse::<f64>().is_err()
                        {
                            return Err(static_error(
                                n,
                                "XTSE0020",
                                "html-version must be a decimal number",
                            ));
                        }
                        let method = n.attribute("method");
                        if method.is_some_and(|method| {
                            !method.contains('{')
                                && !method.contains('}')
                                && !matches!(method, "xml" | "html" | "xhtml" | "text")
                        }) {
                            return Err(error(n, "unsupported result document method"));
                        }
                        let flag = |name: &str| -> Result<Option<Vec<Expr>>, Diagnostic> {
                            n.attribute(name)
                                .map(|value| {
                                    if !value.contains('{') && !value.contains('}') {
                                        boolean_attribute(n, name, false)?;
                                    }
                                    avt(n, value)
                                })
                                .transpose()
                        };
                        out.push(Instruction::ResultDocument(Box::new(ResultDocumentSpec {
                            href: n
                                .attribute("href")
                                .map(|h| avt(n, h))
                                .transpose()?
                                .unwrap_or_default(),
                            method: method.map(|value| avt(n, value)).transpose()?,
                            format: n
                                .attribute("format")
                                .map(|value| avt(n, value).map(|parts| (parts, namespaces(n))))
                                .transpose()?,
                            omit_declaration: flag("omit-xml-declaration")?,
                            standalone: n
                                .attribute("standalone")
                                .map(|value| {
                                    if !value.contains('{') && !value.contains('}') {
                                        standalone(n)?;
                                    }
                                    avt(n, value)
                                })
                                .transpose()?,
                            byte_order_mark: flag("byte-order-mark")?,
                            indent: flag("indent")?,
                            escape_uri_attributes: flag("escape-uri-attributes")?,
                            undeclare_prefixes: flag("undeclare-prefixes")?,
                            include_content_type: flag("include-content-type")?,
                            media_type: n
                                .attribute("media-type")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            encoding,
                            output_version: n
                                .attribute("output-version")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            cdata: n
                                .attribute("cdata-section-elements")
                                .map(|value| {
                                    let mut bindings = namespaces(n);
                                    bindings.remove(crate::qname::XPATH_DEFAULT_NAMESPACE);
                                    if let Some(uri) = n.lookup_namespace_uri(None) {
                                        bindings.insert(
                                            crate::qname::XPATH_DEFAULT_NAMESPACE.into(),
                                            uri.into(),
                                        );
                                    }
                                    avt(n, value).map(|parts| (parts, bindings))
                                })
                                .transpose()?,
                            character_maps: n
                                .attribute("use-character-maps")
                                .unwrap_or("")
                                .split_whitespace()
                                .map(|name| component_name(n, name))
                                .collect::<Result<Vec<_>, _>>()?,
                            doctype_public: n
                                .attribute("doctype-public")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            doctype_system: n
                                .attribute("doctype-system")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            item_separator: n
                                .attribute("item-separator")
                                .map(|value| avt(n, value))
                                .transpose()?,
                            suppress_indentation: n
                                .attribute("suppress-indentation")
                                .unwrap_or("")
                                .split_whitespace()
                                .map(|name| {
                                    let expanded = component_name(n, name)?;
                                    Ok(
                                        if !name.contains(':')
                                            && !name.starts_with("Q{")
                                            && let Some(uri) = n.lookup_namespace_uri(None)
                                        {
                                            format!("Q{{{uri}}}{name}")
                                        } else {
                                            expanded
                                        },
                                    )
                                })
                                .collect::<Result<Vec<_>, Diagnostic>>()?,
                            body: body(n, depth + 1, false)?,
                        })));
                    }
                    "on-empty" | "on-non-empty" => {
                        attrs(n, &["select"])?;
                        let content = match n.attribute("select") {
                            Some(s) => {
                                sequence_select_content(n)?;
                                vec![Instruction::Sequence(expr(n, s)?)]
                            }
                            None => body(n, depth + 1, false)?,
                        };
                        out.push(if n.tag_name().name() == "on-empty" {
                            Instruction::OnEmpty(content)
                        } else {
                            Instruction::OnNonEmpty(content)
                        });
                    }
                    "where-populated" => {
                        attrs(n, &[])?;
                        out.push(Instruction::WherePopulated(body(n, depth + 1, false)?));
                    }
                    "namespace" => {
                        attrs(n, &["name", "select"])?;
                        out.push(Instruction::Namespace(
                            avt(n, required(n, "name")?)?,
                            content(n, depth + 1)?,
                        ));
                    }
                    "try" => {
                        attrs(n, &["select", "rollback-output"])?;
                        boolean_attribute(n, "rollback-output", true)?;
                        let mut catches = vec![];
                        let mut seen_catch = false;
                        for c in n.children() {
                            if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
                                if seen_catch {
                                    return Err(static_error(
                                        c,
                                        "XTSE0010",
                                        "text after xsl:catch in xsl:try",
                                    ));
                                }
                                continue;
                            }
                            if !c.is_element() {
                                continue;
                            }
                            let is_catch = c.tag_name().namespace() == Some(XSL)
                                && c.tag_name().name() == "catch";
                            if is_catch {
                                attrs(c, &["errors", "select"])?;
                                seen_catch = true;
                                let mut errors = vec![];
                                for token in c.attribute("errors").unwrap_or("*").split_whitespace()
                                {
                                    errors.push(error_test(c, token)?);
                                }
                                let content = match c.attribute("select") {
                                    Some(s) => {
                                        empty(c)?;
                                        vec![Instruction::Sequence(expr(c, s)?)]
                                    }
                                    None => body(c, depth + 1, false)?,
                                };
                                catches.push(Catch {
                                    errors,
                                    body: content,
                                });
                            } else if seen_catch {
                                return Err(static_error(
                                    c,
                                    "XTSE0010",
                                    "xsl:catch must follow the body of xsl:try",
                                ));
                            }
                        }
                        if catches.is_empty() {
                            return Err(static_error(n, "XTSE0010", "xsl:try needs a xsl:catch"));
                        }
                        let content = match n.attribute("select") {
                            Some(s) => {
                                if n.children().any(|c| {
                                    c.is_element()
                                        && !(c.tag_name().namespace() == Some(XSL)
                                            && c.tag_name().name() == "catch")
                                }) {
                                    return Err(static_error(
                                        n,
                                        "XTSE3140",
                                        "xsl:try with select cannot have a body",
                                    ));
                                }
                                vec![Instruction::Sequence(expr(n, s)?)]
                            }
                            None => body(n, depth + 1, false)?,
                        };
                        out.push(Instruction::Try {
                            body: content,
                            catches,
                        });
                    }
                    "iterate" => {
                        attrs(n, &["select"])?;
                        let mut params = vec![];
                        let mut on_completion = vec![];
                        for c in n.children() {
                            if !c.is_element() || c.tag_name().namespace() != Some(XSL) {
                                continue;
                            }
                            match c.tag_name().name() {
                                "param" => {
                                    let b = binding(c, true, depth)?;
                                    if b.required || b.tunnel {
                                        return Err(static_error(
                                            c,
                                            "XTSE0010",
                                            "iterate parameters cannot be required or tunnel",
                                        ));
                                    }
                                    if params.iter().any(|p: &Binding| p.name == b.name) {
                                        return Err(static_error(
                                            c,
                                            "XTSE0580",
                                            "duplicate iterate parameter",
                                        ));
                                    }
                                    params.push(b);
                                }
                                "on-completion" => {
                                    attrs(c, &["select"])?;
                                    on_completion = match c.attribute("select") {
                                        Some(s) => {
                                            empty(c)?;
                                            vec![Instruction::Sequence(expr(c, s)?)]
                                        }
                                        None => body(c, depth + 1, false)?,
                                    };
                                }
                                _ => {}
                            }
                        }
                        hoist_body_bindings(&mut params, &mut out);
                        ITERATE_DEPTH.with(|d| d.set(d.get() + 1));
                        let outer_pending = PENDING_TAIL_ERROR.with(|p| p.borrow_mut().take());
                        let iterated = body(n, depth + 1, false);
                        let tail_error = PENDING_TAIL_ERROR.with(|p| p.replace(outer_pending));
                        ITERATE_DEPTH.with(|d| d.set(d.get() - 1));
                        if iterated.is_ok()
                            && let Some(error) = tail_error
                        {
                            return Err(error);
                        }
                        out.push(Instruction::Iterate {
                            select: expr(n, required(n, "select")?)?,
                            params,
                            on_completion,
                            body: iterated?,
                        });
                    }
                    "next-iteration" | "break" if ITERATE_DEPTH.with(std::cell::Cell::get) == 0 => {
                        return Err(static_error(
                            n,
                            "XTSE0010",
                            "xsl:next-iteration and xsl:break must be inside xsl:iterate",
                        ));
                    }
                    "next-iteration" => {
                        note_tail_position(n);
                        attrs(n, &[])?;
                        let mut params = with_params(n, depth, false)?;
                        hoist_body_bindings(&mut params, &mut out);
                        out.push(Instruction::NextIteration(params));
                    }
                    "break" => {
                        note_tail_position(n);
                        attrs(n, &["select"])?;
                        out.push(Instruction::Break(match n.attribute("select") {
                            Some(s) => {
                                empty(n).map_err(|mut e| {
                                    e.code = "XTSE3125".into();
                                    e
                                })?;
                                vec![Instruction::Sequence(expr(n, s)?)]
                            }
                            None => body(n, depth + 1, false)?,
                        }));
                    }
                    "analyze-string" => {
                        attrs(n, &["select", "regex", "flags"])?;
                        let mut matching = None;
                        let mut non_matching = None;
                        let mut fallback_seen = false;
                        for c in n.children() {
                            if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
                                return Err(static_error(
                                    c,
                                    "XTSE0010",
                                    "unexpected text in xsl:analyze-string",
                                ));
                            }
                            if !c.is_element() {
                                continue;
                            }
                            if c.tag_name().namespace() != Some(XSL) {
                                return Err(static_error(
                                    c,
                                    "XTSE0010",
                                    "unexpected element in xsl:analyze-string",
                                ));
                            }
                            if fallback_seen {
                                return Err(static_error(
                                    c,
                                    "XTSE0010",
                                    "xsl:fallback must be the last child of xsl:analyze-string",
                                ));
                            }
                            match c.tag_name().name() {
                                "matching-substring"
                                    if matching.is_none() && non_matching.is_none() =>
                                {
                                    attrs(c, &[])?;
                                    matching = Some(body(c, depth + 1, false)?);
                                }
                                "non-matching-substring" if non_matching.is_none() => {
                                    attrs(c, &[])?;
                                    non_matching = Some(body(c, depth + 1, false)?);
                                }
                                "fallback" => fallback_seen = true,
                                _ => {
                                    return Err(static_error(
                                        c,
                                        "XTSE0010",
                                        "invalid child of xsl:analyze-string",
                                    ));
                                }
                            }
                        }
                        if matching.is_none() && non_matching.is_none() {
                            return Err(static_error(
                                n,
                                "XTSE1130",
                                "xsl:analyze-string needs a matching or non-matching child",
                            ));
                        }
                        out.push(Instruction::AnalyzeString {
                            select: expr(n, required(n, "select")?)?,
                            regex: avt(n, required(n, "regex")?)?,
                            flags: n
                                .attribute("flags")
                                .map(|f| avt(n, f))
                                .transpose()?
                                .unwrap_or_default(),
                            matching: matching.unwrap_or_default(),
                            non_matching: non_matching.unwrap_or_default(),
                        });
                    }
                    "assert" => {
                        attrs(n, &["test", "select", "error-code"])?;
                        out.push(Instruction::If(
                            Expr::Call("not".into(), vec![expr(n, required(n, "test")?)?]),
                            vec![Instruction::AssertFailure(content(n, depth + 1)?)],
                        ));
                    }
                    "message" => {
                        attrs(n, &["select", "terminate", "error-code"])?;
                        // Both select and a sequence constructor may be given: the results are
                        // concatenated into one message.
                        let message = match n.attribute("select") {
                            Some(select)
                                if n.children().any(|c| {
                                    c.is_element()
                                        || c.is_text() && !xml_space(c.text().unwrap_or_default())
                                }) =>
                            {
                                let mut combined = vec![Instruction::Sequence(expr(n, select)?)];
                                combined.extend(body(n, depth + 1, false)?);
                                Content::Body(combined, avt(n, "")?)
                            }
                            _ => content(n, depth + 1)?,
                        };
                        let terminate = match n.attribute("terminate") {
                            Some(value) if value.contains('{') => {
                                Terminate::Dynamic(avt(n, value)?)
                            }
                            _ => Terminate::Fixed(boolean_attribute(n, "terminate", false)?),
                        };
                        out.push(Instruction::Message(
                            message,
                            terminate,
                            n.attribute("error-code")
                                .map(|code| Ok::<_, Diagnostic>((avt(n, code)?, namespaces(n))))
                                .transpose()?,
                        ));
                    }
                    "processing-instruction" => {
                        attrs(n, &["name", "select"])?;
                        out.push(Instruction::Pi(
                            avt(n, required(n, "name")?)?,
                            content(n, depth + 1)?,
                        ));
                    }
                    "sequence" => {
                        attrs(n, &["select"])?;
                        if let Some(select) = n.attribute("select") {
                            sequence_select_content(n)?;
                            out.push(Instruction::Sequence(expr(n, select)?));
                        } else {
                            out.push(Instruction::If(
                                Expr::Call("true".into(), vec![]),
                                body(n, depth + 1, false)?,
                            ));
                        }
                    }
                    "copy" => {
                        attrs(
                            n,
                            &[
                                "select",
                                "copy-namespaces",
                                "inherit-namespaces",
                                "use-attribute-sets",
                            ],
                        )?;
                        out.push(Instruction::Copy {
                            select: n.attribute("select").map(|s| expr(n, s)).transpose()?,
                            namespaces: boolean_attribute(n, "copy-namespaces", true)?,
                            inherit: boolean_attribute(n, "inherit-namespaces", true)?,
                            sets: n
                                .attribute("use-attribute-sets")
                                .map(|names| set_names(n, names).map(Instruction::UseSets))
                                .transpose()?
                                .into_iter()
                                .collect(),
                            body: body(n, depth + 1, false)?,
                        });
                    }
                    "copy-of" => {
                        for attribute in n
                            .attributes()
                            .filter(|attribute| attribute.namespace().is_none())
                        {
                            if !matches!(
                                attribute.name(),
                                "select"
                                    | "copy-namespaces"
                                    | "copy-accumulators"
                                    | "type"
                                    | "validation"
                                    | "default-collation"
                                    | "default-mode"
                                    | "default-validation"
                                    | "exclude-result-prefixes"
                                    | "expand-text"
                                    | "extension-element-prefixes"
                                    | "use-when"
                                    | "version"
                                    | "xpath-default-namespace"
                            ) {
                                return Err(static_error(
                                    n,
                                    "XTSE0090",
                                    format!("invalid xsl:copy-of attribute: {}", attribute.name()),
                                ));
                            }
                        }
                        attrs(n, &["select", "copy-namespaces"])?;
                        required_empty(n)?;
                        out.push(Instruction::CopyOf(
                            expr(n, required(n, "select")?)?,
                            boolean_attribute(n, "copy-namespaces", true)?,
                        ));
                    }
                    "document" => {
                        attrs(n, &[])?;
                        out.push(Instruction::Document(body(n, depth + 1, false)?));
                    }
                    "variable" => out.push(Instruction::Bind(binding(n, false, depth)?)),
                    "for-each" => {
                        attrs(n, &["select"])?;
                        out.push(Instruction::ForEach(
                            expr(n, required(n, "select")?)?,
                            sorts(n)?,
                            body(n, depth + 1, false)?,
                        ));
                    }
                    "merge" => {
                        out.push(compile_merge(n, depth)?);
                    }
                    "fork" => {
                        // Without streaming, every branch is evaluated against the same focus and the
                        // results are concatenated in order.
                        attrs(n, &[])?;
                        for branch in n.children() {
                            let bad = if branch.is_element() {
                                !(branch.tag_name().namespace() == Some(XSL)
                                    && matches!(
                                        branch.tag_name().name(),
                                        "sequence" | "for-each-group" | "fallback"
                                    ))
                            } else {
                                branch.is_text() && !xml_space(branch.text().unwrap_or_default())
                            };
                            if bad {
                                return Err(static_error(
                                    branch,
                                    "XTSE0010",
                                    "xsl:fork may only contain xsl:sequence and xsl:for-each-group",
                                ));
                            }
                        }
                        out.extend(body(n, depth + 1, false)?);
                    }
                    "source-document" => {
                        // Without streaming this is `for-each` over `doc(href)`. A streamable
                        // body is simply evaluated on the loaded tree.
                        attrs(
                            n,
                            &[
                                "href",
                                "streamable",
                                "validation",
                                "type",
                                "use-accumulators",
                            ],
                        )?;
                        let parts = avt(n, required(n, "href")?)?;
                        let href = if parts.is_empty() {
                            Expr::String(String::new())
                        } else {
                            Expr::Call(
                                "string-join".into(),
                                vec![Expr::Sequence(parts), Expr::String(String::new())],
                            )
                        };
                        // The wrapper carries the static base URI that resolves relative hrefs.
                        let document = Expr::LookupContext(
                            Box::new(Expr::Call("doc".into(), vec![href])),
                            namespaces(n).clone(),
                        );
                        out.push(Instruction::ForEach(
                            document,
                            vec![],
                            body(n, depth + 1, false)?,
                        ));
                    }
                    "for-each-group" => {
                        // These attributes belonged to an earlier draft and are
                        // not part of the XSLT 3.0 instruction.
                        if let Some(name) = ["bind-group", "bind-grouping-key"]
                            .into_iter()
                            .find(|name| n.attribute(*name).is_some())
                        {
                            return Err(static_error(
                                n,
                                "XTSE0090",
                                format!("invalid grouping attribute: {name}"),
                            ));
                        }
                        attrs(
                            n,
                            &[
                                "select",
                                "group-by",
                                "group-adjacent",
                                "group-starting-with",
                                "group-ending-with",
                                "composite",
                                "collation",
                            ],
                        )?;
                        let composite = boolean_attribute(n, "composite", false)?;
                        let given = [
                            "group-by",
                            "group-adjacent",
                            "group-starting-with",
                            "group-ending-with",
                        ]
                        .into_iter()
                        .filter(|a| n.attribute(*a).is_some())
                        .collect::<Vec<_>>();
                        let [attribute] = given.as_slice() else {
                            return Err(static_error(
                                n,
                                "XTSE1080",
                                "exactly one grouping attribute is required",
                            ));
                        };
                        if !matches!(*attribute, "group-by" | "group-adjacent")
                            && (n.attribute("collation").is_some()
                                || n.attribute("composite").is_some())
                        {
                            return Err(static_error(
                                n,
                                "XTSE1090",
                                "collation and composite require group-by or group-adjacent",
                            ));
                        }
                        if n.attribute("collation").is_some_and(|c| c.contains('{')) {
                            return Err(error(n, "unsupported grouping collation"));
                        }
                        let collation = match n.attribute("collation") {
                            Some(uri) => {
                                crate::collation::Collation::parse(uri.trim()).map_err(|_| {
                                    static_error(n, "XTDE1110", "unsupported collation")
                                })?
                            }
                            None => match default_collation(n) {
                                Some(uri) => crate::collation::Collation::parse(&uri)?,
                                None => crate::collation::Collation::Codepoint,
                            },
                        };
                        let value = n.attribute(*attribute).unwrap();
                        let grouping = match *attribute {
                            "group-by" => Grouping::By(expr(n, value)?, composite, collation),
                            "group-adjacent" => {
                                Grouping::Adjacent(expr(n, value)?, composite, collation)
                            }
                            "group-starting-with" => Grouping::Starting(crate::pattern::parse(
                                value,
                                namespaces(n),
                                xslt_version(n),
                            )?),
                            _ => Grouping::Ending(crate::pattern::parse(
                                value,
                                namespaces(n),
                                xslt_version(n),
                            )?),
                        };
                        out.push(Instruction::ForEachGroup(
                            expr(n, required(n, "select")?)?,
                            grouping,
                            sorts(n)?,
                            body(n, depth + 1, false)?,
                        ));
                    }
                    "if" => {
                        attrs(n, &["test"])?;
                        out.push(Instruction::If(
                            expr(n, required(n, "test")?)?,
                            body(n, depth + 1, false)?,
                        ));
                    }
                    "choose" => {
                        let mut branches = vec![];
                        for (test, c) in choose_branches(n)? {
                            branches.push((test, body(c, depth + 1, false)?));
                        }
                        out.push(Instruction::Choose(branches));
                    }
                    "apply-imports" => {
                        attrs(n, &[])?;
                        out.push(Instruction::ApplyImports(with_params(n, depth, false)?));
                    }
                    "next-match" => {
                        attrs(n, &[])?;
                        out.push(Instruction::NextMatch(with_params(n, depth, false)?));
                    }
                    "call-template" => {
                        attrs(n, &["name"])?;
                        let id = component_name(n, required(n, "name")?)?;
                        let params = with_params(n, depth, false)?;
                        out.push(Instruction::Call(id, params));
                    }
                    _ if forwards_compatible(n) => {
                        // An instruction from a later version: run its xsl:fallback children, or
                        // fail at run time when there are none.
                        let fallbacks: Vec<Node<'_, '_>> = n
                            .children()
                            .filter(|c| {
                                c.is_element()
                                    && c.tag_name().namespace() == Some(XSL)
                                    && c.tag_name().name() == "fallback"
                            })
                            .collect();
                        if fallbacks.is_empty() {
                            out.push(Instruction::Sequence(Expr::Call(
                                "error".into(),
                                vec![Expr::Call(
                                    "QName".into(),
                                    vec![
                                        Expr::String("http://www.w3.org/2005/xqt-errors".into()),
                                        Expr::String("XTDE1450".into()),
                                    ],
                                )],
                            )));
                        }
                        for fallback in fallbacks {
                            out.extend(body(fallback, depth + 1, false)?);
                        }
                    }
                    other if !KNOWN_XSLT_ELEMENTS.contains(&other) => {
                        return Err(static_error(
                            n,
                            "XTSE0010",
                            format!("unknown XSLT instruction: {other}"),
                        ));
                    }
                    other
                        if DECLARATION_ELEMENTS.contains(&other)
                            || SUBORDINATE_ELEMENTS.contains(&other) =>
                    {
                        return Err(static_error(
                            n,
                            match other {
                                "include" => "XTSE0170",
                                "import" => "XTSE0190",
                                _ => "XTSE0010",
                            },
                            format!("xsl:{other} is not allowed in a sequence constructor"),
                        ));
                    }
                    other => {
                        return Err(error(n, format!("unsupported XSLT instruction: {other}")));
                    }
                }
            } else {
                let extensions = extension_uris(n)?;
                if n.tag_name()
                    .namespace()
                    .is_some_and(|uri| extensions.contains(uri))
                {
                    // No extension instructions are implemented: use the fallback, or fail
                    // when the instruction is evaluated (XTDE1450).
                    let fallbacks: Vec<_> = n
                        .children()
                        .filter(|c| {
                            c.is_element()
                                && c.tag_name().namespace() == Some(XSL)
                                && c.tag_name().name() == "fallback"
                        })
                        .collect();
                    if fallbacks.is_empty() {
                        out.push(Instruction::Sequence(Expr::Call(
                            "error".into(),
                            vec![Expr::Call(
                                "QName".into(),
                                vec![
                                    Expr::String("http://www.w3.org/2005/xqt-errors".into()),
                                    Expr::String("XTDE1450".into()),
                                ],
                            )],
                        )));
                    }
                    for fallback in fallbacks {
                        out.extend(body(fallback, depth + 1, false)?);
                    }
                    continue;
                }
                if n.attribute((XSL, "default-mode")).is_some() {
                    default_mode(n)?;
                }
                let mut attributes = vec![];
                for a in n.attributes() {
                    if a.namespace() == Some(XSL) {
                        if [
                            "version",
                            "exclude-result-prefixes",
                            "extension-element-prefixes",
                            "xpath-default-namespace",
                            "inherit-namespaces",
                            "default-mode",
                            "default-collation",
                            "expand-text",
                            "use-when",
                            "use-attribute-sets",
                        ]
                        .contains(&a.name())
                        {
                            continue;
                        }
                        match a.name() {
                            "type" => {
                                return Err(static_error(
                                    n,
                                    "XTSE1660",
                                    "xsl:type needs a schema-aware processor",
                                ));
                            }
                            "validation" | "default-validation" => {
                                if matches!(a.value(), "strip" | "preserve" | "lax") {
                                    continue;
                                }
                                return Err(static_error(
                                    n,
                                    "XTSE1660",
                                    "validation needs a schema-aware processor",
                                ));
                            }
                            _ => {
                                return Err(static_error(
                                    n,
                                    "XTSE0805",
                                    format!(
                                        "unknown XSLT attribute on literal result: {}",
                                        a.name()
                                    ),
                                ));
                            }
                        }
                    }
                    attributes.push((
                        crate::result::attribute_name(n, a.name(), a.namespace()),
                        avt(n, a.value())?,
                    ));
                }
                let mut element = crate::result::source_element(n, false);
                element.inherit_namespaces =
                    boolean_value(n, n.attribute((XSL, "inherit-namespaces")), true)?;
                let in_scope_namespaces = element.namespaces.clone();
                let excluded = excluded_uris(n)?;
                element
                    .namespaces
                    .retain(|_, uri| uri != XSL && !excluded.contains(uri));
                let mut inner = body(n, depth + 1, false)?;
                if let Some(sets) = n.attribute((XSL, "use-attribute-sets")) {
                    // Literal attributes follow the sets so that they take precedence.
                    inner.insert(0, Instruction::LiteralAttributes(attributes));
                    inner.insert(0, Instruction::UseSets(set_names(n, sets)?));
                    attributes = vec![];
                }
                out.push(Instruction::Element {
                    element,
                    in_scope_namespaces,
                    attributes,
                    body: inner,
                });
            }
        }
    }
    if out
        .iter()
        .any(|i| matches!(i, Instruction::OnEmpty(_) | Instruction::OnNonEmpty(_)))
    {
        let on_empty = out
            .iter()
            .position(|i| matches!(i, Instruction::OnEmpty(_)));
        if on_empty.is_some_and(|index| index + 1 != out.len()) {
            return Err(static_error(
                parent,
                "XTSE0010",
                "xsl:on-empty must be the final instruction in its sequence constructor",
            ));
        }
        return Ok(vec![Instruction::Populated {
            main: out,
            has_on_empty: on_empty.is_some(),
        }]);
    }
    Ok(out)
}
fn map_entry_expr(n: Node<'_, '_>, depth: usize) -> Result<Expr, Diagnostic> {
    attrs(n, &["key", "select"])?;
    let key = expr(n, required(n, "key")?)?;
    let value = if let Some(select) = unqualified_attribute(n, "select") {
        sequence_select_content(n).map_err(|mut error| {
            error.code = "XTSE3280".into();
            error
        })?;
        expr(n, select)?
    } else {
        function_expression(n, body(n, depth + 1, false)?, false)?
    };
    Ok(Expr::Call("map:entry".into(), vec![key, value]))
}
fn error_test(
    n: Node<'_, '_>,
    token: &str,
) -> Result<(Option<String>, Option<String>), Diagnostic> {
    if token == "*" {
        return Ok((None, None));
    }
    if let Some(local) = token.strip_prefix("*:") {
        return Ok((None, Some(local.to_owned())));
    }
    if let Some(rest) = token.strip_prefix("Q{") {
        let (uri, local) = rest
            .split_once('}')
            .ok_or_else(|| static_error(n, "XTSE0020", "invalid error name test"))?;
        return Ok((
            Some(uri.to_owned()),
            (local != "*").then(|| local.to_owned()),
        ));
    }
    if let Some((prefix, local)) = token.split_once(':') {
        let uri = namespaces(n)
            .get(prefix)
            .cloned()
            .ok_or_else(|| static_error(n, "XTSE0280", format!("unbound prefix: {prefix}")))?;
        return Ok((Some(uri), (local != "*").then(|| local.to_owned())));
    }
    Ok((Some(String::new()), Some(token.to_owned())))
}
/// Flatten the character maps named by `use-character-maps`, following nested uses.
fn resolve_character_maps(
    maps: &BTreeMap<String, CharacterMap>,
    used: &[String],
) -> Result<BTreeMap<char, String>, Diagnostic> {
    fn visit(
        name: &str,
        maps: &BTreeMap<String, CharacterMap>,
        stack: &mut Vec<String>,
        out: &mut BTreeMap<char, String>,
    ) -> Result<(), Diagnostic> {
        let Some((uses, entries)) = maps.get(name) else {
            return Err(Diagnostic::new(
                "XTSE1590",
                format!("unknown character map: {name}"),
                "compile",
            ));
        };
        if stack.iter().any(|s| s == name) {
            return Err(Diagnostic::new(
                "XTSE1600",
                format!("character map uses itself: {name}"),
                "compile",
            ));
        }
        stack.push(name.to_owned());
        for used in uses {
            visit(used, maps, stack, out)?;
        }
        stack.pop();
        // Characters of the using map override those of the maps it uses.
        for (c, s) in entries {
            out.insert(*c, s.clone());
        }
        Ok(())
    }
    let mut out = BTreeMap::new();
    for name in used {
        visit(name, maps, &mut vec![], &mut out)?;
    }
    Ok(out)
}
fn set_names(n: Node<'_, '_>, value: &str) -> Result<Vec<String>, Diagnostic> {
    value
        .split([' ', '\t', '\r', '\n'])
        .filter(|s| !s.is_empty())
        .map(|s| {
            component_name(n, s).map_err(|mut e| {
                if e.code == "XTSE0020" {
                    e.code = "XTSE0710".into();
                }
                e
            })
        })
        .collect()
}
fn default_mode(n: Node<'_, '_>) -> Result<String, Diagnostic> {
    for ancestor in n.ancestors().filter(|n| n.is_element()) {
        let value = if ancestor.tag_name().namespace() == Some(XSL) {
            ancestor.attribute("default-mode")
        } else {
            ancestor.attribute((XSL, "default-mode"))
        };
        if let Some(value) = value {
            if value.trim() == "#unnamed" {
                return Ok(String::new());
            }
            let name = component_name(ancestor, value)?;
            check_component_namespace(ancestor, &name, false)?;
            return Ok(name);
        }
    }
    Ok(String::new())
}
thread_local! {
    /// Modes used by templates and apply-templates, with the module that uses them.
    static USED_MODES: std::cell::RefCell<std::collections::BTreeSet<(u64, String)>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}
fn mode(n: Node<'_, '_>, value: &str, current: bool) -> Result<String, Diagnostic> {
    let resolved = resolve_mode(n, value, current)?;
    if resolved != "#current" {
        let module = module_fingerprint(n);
        USED_MODES.with(|used| used.borrow_mut().insert((module, resolved.clone())));
    }
    Ok(resolved)
}
fn resolve_mode(n: Node<'_, '_>, value: &str, current: bool) -> Result<String, Diagnostic> {
    let value = value.trim();
    if value == "#default" {
        return default_mode(n);
    }
    if value == "#unnamed" {
        return Ok(String::new());
    }
    if current && value == "#current" {
        return Ok(value.into());
    }
    let name = component_name(n, value)?;
    check_component_namespace(n, &name, false)?;
    Ok(name)
}
struct OutputProperty {
    precedence: u32,
    value: String,
    conflict: Option<Diagnostic>,
}

#[derive(Default)]
struct OutputGroup {
    properties: BTreeMap<String, OutputProperty>,
    cdata_elements: Vec<String>,
    suppress_indentation: Vec<String>,
    character_maps: Vec<String>,
}

fn apply_output_properties(
    sheet: &mut crate::result::Serialization,
    properties: &BTreeMap<String, OutputProperty>,
) -> Result<(), Diagnostic> {
    for property in properties.values() {
        if let Some(error) = &property.conflict {
            return Err(error.clone());
        }
    }
    let get = |name: &str| properties.get(name).map(|property| property.value.as_str());
    let method = get("method").unwrap_or("xml");
    sheet.text_output = method == "text";
    sheet.markup = match method {
        "xml" | "text" => crate::result::Markup::Xml,
        "html" => crate::result::Markup::Html,
        "xhtml" => crate::result::Markup::Xhtml,
        _ => {
            return Err(Diagnostic::new(
                "RUST_XSLT_UNSUPPORTED",
                "unsupported output method",
                "compile",
            ));
        }
    };
    if method == "xml" && get("version").is_some_and(|version| version != "1.0") {
        return Err(Diagnostic::new(
            "RUST_XSLT_UNSUPPORTED",
            "only XML 1.0 output is currently supported",
            "compile",
        ));
    }
    sheet.encoding = get("encoding")
        .and_then(crate::result::Encoding::parse)
        .unwrap_or_default();
    sheet.unsupported_encoding = get("encoding")
        .filter(|value| crate::result::Encoding::parse(value).is_none())
        .map(str::to_owned);
    sheet.normalization = crate::result::Normalization::parse(get("normalization-form"));
    sheet.indent = get("indent") == Some("yes");
    sheet.escape_uri_attributes = get("escape-uri-attributes") != Some("no");
    sheet.undeclare_prefixes = get("undeclare-prefixes") == Some("yes");
    sheet.include_content_type = get("include-content-type") != Some("no");
    sheet.media_type = get("media-type").map(str::to_owned);
    sheet.item_separator = get("item-separator")
        .filter(|value| *value != "#absent")
        .map(str::to_owned);
    sheet.byte_order_mark = get("byte-order-mark") == Some("yes");
    sheet.omit_specified = properties.contains_key("omit-xml-declaration");
    sheet.omit_declaration =
        get("omit-xml-declaration").map_or(method == "html", |value| value == "yes");
    sheet.standalone = match get("standalone") {
        None | Some("omit") => None,
        value => Some(value == Some("yes")),
    };
    let html5 = matches!(method, "html" | "xhtml")
        && get("html-version")
            .and_then(|version| version.trim().parse::<f64>().ok())
            .is_some_and(|version| version >= 5.0);
    if get("doctype-public").is_some() || get("doctype-system").is_some() || html5 {
        sheet.doctype = Some(crate::result::Doctype {
            public: get("doctype-public").map(str::to_owned),
            system: get("doctype-system").map(str::to_owned),
            html5,
        });
    }
    Ok(())
}

struct ModeProperty<T> {
    value: Option<(u32, T, bool)>,
}
impl<T> Default for ModeProperty<T> {
    fn default() -> Self {
        Self { value: None }
    }
}
impl<T: Clone + PartialEq> ModeProperty<T> {
    fn add(&mut self, precedence: u32, value: Option<T>) {
        let Some(value) = value else { return };
        match &mut self.value {
            Some((rank, old, conflict)) if *rank == precedence => *conflict |= *old != value,
            Some((rank, _, _)) if *rank > precedence => {}
            slot => *slot = Some((precedence, value, false)),
        }
    }
    fn resolved(&self) -> Result<Option<T>, Diagnostic> {
        match &self.value {
            Some((_, _, true)) => Err(Diagnostic::new(
                "XTSE0545",
                "conflicting mode declarations",
                "compile",
            )),
            Some((_, value, false)) => Ok(Some(value.clone())),
            None => Ok(None),
        }
    }
}

#[derive(Default)]
struct ModeDeclarations {
    policy: ModeProperty<crate::mode::OnNoMatch>,
    multiple: ModeProperty<bool>,
    visibility: ModeProperty<crate::mode::Visibility>,
    warning: ModeProperty<bool>,
    warning_no_match: ModeProperty<bool>,
    streamable: ModeProperty<bool>,
    typed: ModeProperty<crate::mode::Typed>,
    accumulators: ModeProperty<crate::mode::AccumulatorUse>,
}

#[derive(Debug)]
pub(crate) struct AccumulatorRule {
    pub branches: Vec<crate::pattern::Branch>,
    pub end: bool,
    pub select: Expr,
}
#[derive(Debug)]
pub(crate) struct Accumulator {
    pub initial: Expr,
    pub ty: Option<crate::seqtype::SequenceType>,
    pub rules: Vec<AccumulatorRule>,
    pub precedence: u32,
}

fn accumulator_use(
    n: Node<'_, '_>,
    value: &str,
) -> Result<crate::mode::AccumulatorUse, Diagnostic> {
    let words: Vec<_> = value.split_whitespace().collect();
    if words == ["#all"] {
        return Ok(crate::mode::AccumulatorUse::All);
    }
    let mut names = BTreeSet::new();
    for word in words {
        if word.starts_with('#') || !names.insert(component_name(n, word)?) {
            return Err(static_error(
                n,
                "XTSE3300",
                "invalid or duplicate accumulator name",
            ));
        }
    }
    Ok(crate::mode::AccumulatorUse::Names(names))
}

fn add_accumulator(
    n: Node<'_, '_>,
    sheet: &mut Stylesheet,
    precedence: u32,
) -> Result<(), Diagnostic> {
    attrs(n, &["name", "initial-value", "as", "streamable"])?;
    let name = component_name(n, required(n, "name")?)?;
    check_component_namespace(n, &name, false)?;
    boolean_attribute(n, "streamable", false)?;
    let initial = expr(n, required(n, "initial-value")?)?;
    let ty = n
        .attribute("as")
        .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(n)))
        .transpose()?;
    let mut rules = Vec::new();
    for child in n.children() {
        if child.is_text() && !xml_space(child.text().unwrap_or_default()) {
            return Err(static_error(
                child,
                "XTSE0010",
                "unexpected accumulator text",
            ));
        }
        if !child.is_element() || use_when_excludes(child)? {
            continue;
        }
        if child.tag_name().namespace() != Some(XSL)
            || child.tag_name().name() != "accumulator-rule"
        {
            return Err(static_error(
                child,
                "XTSE0010",
                "expected xsl:accumulator-rule",
            ));
        }
        attrs(child, &["match", "phase", "select"])?;
        let end = match child.attribute("phase").unwrap_or("start").trim() {
            "start" => false,
            "end" => true,
            _ => return Err(static_error(child, "XTSE0020", "invalid accumulator phase")),
        };
        let branches = crate::pattern::parse(
            required(child, "match")?,
            namespaces(child),
            xslt_version(child),
        )?;
        // The new value is `select` or, when absent, the result of the rule's content, which
        // runs as a function of the matched node and the current `$value`.
        let select = match child.attribute("select") {
            Some(select) => {
                empty(child)?;
                expr(child, select)?
            }
            None => context_function_call_with(body(child, 1, false)?, &["value"]),
        };
        rules.push(AccumulatorRule {
            branches,
            end,
            select,
        });
    }
    if rules.is_empty() {
        return Err(static_error(n, "XTSE0010", "accumulator requires a rule"));
    }
    if let Some(previous) = sheet.accumulators.get(&name) {
        if previous.precedence == precedence {
            return Err(static_error(n, "XTSE3350", "duplicate accumulator"));
        }
        if previous.precedence > precedence {
            return Ok(());
        }
    }
    sheet.accumulators.insert(
        name,
        Accumulator {
            initial,
            ty,
            rules,
            precedence,
        },
    );
    Ok(())
}

#[derive(Debug)]
pub(crate) struct NamespaceAlias {
    pub target: String,
    pub prefix: String,
    precedence: u32,
    conflict: bool,
}

fn add_namespace_alias(
    n: Node<'_, '_>,
    sheet: &mut Stylesheet,
    precedence: u32,
) -> Result<(), Diagnostic> {
    attrs(n, &["stylesheet-prefix", "result-prefix"])?;
    empty(n)?;
    let resolve = |name: &str| -> Result<(String, String), Diagnostic> {
        let prefix = required(n, name)?.trim();
        if prefix == "#default" {
            return Ok((
                String::new(),
                n.lookup_namespace_uri(None).unwrap_or("").to_owned(),
            ));
        }
        let uri = if prefix == "xml" {
            "http://www.w3.org/XML/1998/namespace"
        } else {
            n.lookup_namespace_uri(Some(prefix)).ok_or_else(|| {
                static_error(n, "XTSE0812", format!("unbound namespace prefix: {prefix}"))
            })?
        };
        Ok((prefix.to_owned(), uri.to_owned()))
    };
    let (_, literal) = resolve("stylesheet-prefix")?;
    let (prefix, target) = resolve("result-prefix")?;
    let candidate = NamespaceAlias {
        target,
        prefix,
        precedence,
        conflict: false,
    };
    match sheet.namespace_aliases.get_mut(&literal) {
        Some(old) if old.precedence > precedence => {}
        Some(old) if old.precedence == precedence => {
            old.conflict |= old.target != candidate.target;
            old.target = candidate.target;
            old.prefix = candidate.prefix;
        }
        _ => {
            sheet.namespace_aliases.insert(literal, candidate);
        }
    }
    Ok(())
}

struct Declarations<'a> {
    sheet: &'a mut Stylesheet,
    output_properties: &'a mut BTreeMap<String, OutputGroup>,
    mode_declarations: &'a mut BTreeMap<String, ModeDeclarations>,
    functions: &'a mut BTreeMap<(String, usize), xpath::UserFunction>,
    keys: &'a mut BTreeMap<String, Vec<xpath::KeyDefinition>>,
    attribute_sets: &'a mut BTreeMap<String, AttributeSet>,
    character_maps: &'a mut BTreeMap<String, CharacterMap>,
    decimal_formats: &'a mut BTreeMap<String, crate::format_number::Format>,
    counter: &'a mut u32,
    global_precedence: &'a mut BTreeMap<String, u32>,
    function_precedence: &'a mut BTreeMap<(String, usize), u32>,
}
type CharacterMap = (Vec<String>, Vec<(char, String)>);
type Resolver<'a> = &'a dyn Fn(&str) -> Result<String, Diagnostic>;
/// Process the `xsl:import` declarations of a module, and of the modules it includes, in document
/// order. Each imported module is compiled with a precedence below the importing module.
fn imports_of(
    root: Node<'_, '_>,
    state: &mut Declarations<'_>,
    resolver: Option<Resolver<'_>>,
    depth: usize,
) -> Result<(), Diagnostic> {
    for n in root.children() {
        if !(n.is_element()
            && n.tag_name().namespace() == Some(XSL)
            && matches!(n.tag_name().name(), "import" | "include" | "use-package"))
            || use_when_excludes(n)?
        {
            continue;
        }
        let using_package = n.tag_name().name() == "use-package";
        let including = n.tag_name().name() == "include";
        let package_key;
        let href = if using_package {
            // Packages are requested from the resolver by name and version range.
            attrs(n, &["name", "package-version"])?;
            let name = required(n, "name")?;
            if let Some(range) = n.attribute("package-version")
                && !valid_package_version(range.trim(), true)
            {
                // A malformed range is a syntax error; a quoted one is taken for a name that no
                // package carries.
                return Err(static_error(
                    n,
                    if range.contains(['\'', '"']) {
                        "XTSE3000"
                    } else {
                        "XTSE0020"
                    },
                    format!("invalid package-version range: {range}"),
                ));
            }
            package_key = format!(
                "package:{}@{}",
                name.trim(),
                n.attribute("package-version").unwrap_or("*").trim()
            );
            package_key.as_str()
        } else {
            let href = required(n, "href")?;
            attrs(n, &["href"])?;
            empty(n)?;
            href
        };
        let Some(resolver) = resolver else {
            if including {
                // The include arm reports a missing resolver itself.
                continue;
            }
            return Err(error(n, "xsl:import needs a resource resolver"));
        };
        if depth >= 32 {
            if including {
                continue;
            }
            return Err(static_error(n, "XTSE0210", "stylesheet import is too deep"));
        }
        let module_uri = if using_package {
            None
        } else {
            crate::uri_resolution::resolve(href, stylesheet_base_uri(n).as_deref()).ok()
        };
        let text = resolver(module_uri.as_deref().unwrap_or(href)).map_err(|e| {
            if using_package {
                static_error(
                    n,
                    "XTSE3000",
                    format!("no package matches {href}: {}", e.message),
                )
            } else {
                e
            }
        })?;
        let text = expand_shadow_attributes(&text)?.into_owned();
        if using_package {
            // A package used more than once (a diamond) is loaded only once.
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            text.hash(&mut hasher);
            let fingerprint = hasher.finish();
            let seen = LOADED_PACKAGES.with(|loaded| {
                let mut loaded = loaded.borrow_mut();
                let seen = loaded.contains(&fingerprint);
                loaded.push(fingerprint);
                seen
            });
            if seen {
                continue;
            }
        }
        let doc = crate::parse(&text, "compile")?;
        let module_root = doc.root_element();
        let _module = enter_module(
            Some(module_uri.as_deref().unwrap_or(href)),
            n,
            if including { "XTSE0180" } else { "XTSE0210" },
        )?;
        if including {
            with_module_base(module_uri, || {
                imports_of(module_root, state, Some(resolver), depth + 1)
            })?;
        } else {
            if let Some(uri) = &module_uri {
                state
                    .sheet
                    .stylesheet_sources
                    .insert(uri.clone(), text.clone());
            }
            if using_package {
                IN_USED_PACKAGE.with(|d| d.set(d.get() + 1));
            }
            let loaded = with_module_base(module_uri, || {
                declarations(module_root, state, Some(resolver), depth + 1, None)
            });
            if using_package {
                IN_USED_PACKAGE.with(|d| d.set(d.get() - 1));
            }
            loaded?;
            if using_package {
                // The package just loaded is the most recent one to publish its exports.
                let id = PACKAGES_SEEN.with(std::cell::Cell::get);
                let key = (module_fingerprint(n), n.range().start);
                USE_PACKAGE_IDS.with(|ids| ids.borrow_mut().insert(key, id));
            }
        }
    }
    Ok(())
}
fn declarations(
    root: Node<'_, '_>,
    state: &mut Declarations<'_>,
    resolver: Option<Resolver<'_>>,
    depth: usize,
    inherited: Option<u32>,
) -> Result<(), Diagnostic> {
    let overriding =
        root.tag_name().namespace() == Some(XSL) && root.tag_name().name() == "override";
    if !overriding {
        module_version(root)?;
    }
    if root.tag_name().namespace() != Some(XSL) {
        let precedence = inherited.unwrap_or_else(|| {
            let own = *state.counter;
            *state.counter += 1;
            own
        });
        state
            .sheet
            .templates
            .push(simplified_template(root, precedence)?);
        return Ok(());
    }
    // Imported modules rank below this module and earlier imports rank below later ones. Imports
    // of included modules belong to the including module, so they are handled here too.
    if inherited.is_none() {
        let scope_start = PACKAGES_SEEN.with(std::cell::Cell::get);
        imports_of(root, state, resolver, depth)?;
        // Only the packages this module uses are in scope for its own declarations.
        EXPORT_SCOPE_START.with(|start| start.set(scope_start));
        // This module's own components start here; used packages have been validated already.
        DECLARED.with(|d| d.borrow_mut().clear());
        EXPOSES.with(|e| e.borrow_mut().clear());
    }
    let Declarations {
        sheet,
        output_properties,
        mode_declarations,
        functions,
        keys,
        attribute_sets,
        character_maps,
        decimal_formats,
        counter,
        global_precedence,
        function_precedence,
    } = state;
    let precedence = inherited.unwrap_or_else(|| {
        let own = **counter;
        **counter += 1;
        own
    });
    let mut other_seen = false;
    for n in root.children() {
        if n.is_text() && !xml_space(n.text().unwrap_or_default()) {
            return Err(static_error(n, "XTSE0120", "unexpected top-level text"));
        }
        if !n.is_element() {
            continue;
        }
        if n.tag_name().namespace() != Some(XSL) {
            // Namespaced top-level data is metadata for stylesheet tools and
            // is not an instruction to execute.
            if n.tag_name().namespace().is_some() {
                continue;
            }
            return Err(static_error(
                n,
                "XTSE0130",
                "top-level elements must be in a namespace",
            ));
        }
        if use_when_excludes(n)? {
            continue;
        }
        if n.tag_name().name() == "import" {
            // XSLT 3.0 lifted the rule that imports come first.
            if other_seen && xslt_version(n) < 3 {
                return Err(static_error(
                    n,
                    "XTSE0200",
                    "xsl:import must precede all other declarations",
                ));
            }
            continue;
        }
        // Saxon, and the DocBook stylesheets that depend on it, accept xsl:import after xsl:include.
        if !matches!(n.tag_name().name(), "include" | "use-package") {
            other_seen = true;
        }
        record_declared(n, overriding)?;
        match n.tag_name().name() {
            "global-context-item" => global_context_item(n, sheet)?,
            "use-package"
                if depth > 0
                    && inherited.is_none()
                    && !(root.tag_name().namespace() == Some(XSL)
                        && root.tag_name().name() == "package") =>
            {
                return Err(static_error(
                    n,
                    "XTSE3008",
                    "xsl:use-package is not allowed in an imported module",
                ));
            }
            "use-package" => {
                // The package itself was loaded with the imports; its overrides are declarations
                // of this module, so they outrank the package's own components.
                attrs(n, &["name", "package-version"])?;
                check_accept_against_overrides(n)?;
                let used_package = USE_PACKAGE_IDS.with(|ids| {
                    ids.borrow()
                        .get(&(module_fingerprint(n), n.range().start))
                        .copied()
                });
                for c in n.children().filter(|c| c.is_element()) {
                    if c.tag_name().namespace() != Some(XSL) {
                        return Err(static_error(
                            c,
                            "XTSE0010",
                            "unexpected element in xsl:use-package",
                        ));
                    }
                    match c.tag_name().name() {
                        "accept" => {
                            attrs(c, &["component", "names", "visibility"])?;
                            empty(c)?;
                            if let Some(package) = used_package {
                                apply_accept(c, package)?;
                            }
                        }
                        "override" => {
                            attrs(c, &[])?;
                            check_override_content(c)?;
                            declarations(
                                c,
                                &mut Declarations {
                                    sheet,
                                    output_properties,
                                    mode_declarations,
                                    functions,
                                    keys,
                                    attribute_sets,
                                    character_maps,
                                    decimal_formats,
                                    counter,
                                    global_precedence,
                                    function_precedence,
                                },
                                resolver,
                                depth + 1,
                                Some(precedence),
                            )?;
                        }
                        _ => {
                            return Err(static_error(
                                c,
                                "XTSE0010",
                                "xsl:use-package may contain only xsl:accept and xsl:override",
                            ));
                        }
                    }
                }
            }
            "expose" => {
                attrs(n, &["component", "names", "visibility"])?;
                empty(n)?;
                record_expose(n)?;
            }
            "accept" | "override" => {
                return Err(static_error(
                    n,
                    "XTSE0010",
                    "xsl:accept and xsl:override belong inside xsl:use-package",
                ));
            }
            "namespace-alias" => add_namespace_alias(n, sheet, precedence)?,
            "accumulator" => add_accumulator(n, sheet, precedence)?,
            "mode" => {
                use crate::mode::OnNoMatch;
                attrs(
                    n,
                    &[
                        "name",
                        "on-no-match",
                        "on-multiple-match",
                        "warning-on-multiple-match",
                        "warning-on-no-match",
                        "streamable",
                        "use-accumulators",
                        "visibility",
                        "typed",
                    ],
                )?;
                empty(n)?;
                if boolean_attribute(n, "streamable", false)? {
                    return Err(error(n, "XSLT streamable modes are not implemented"));
                }
                let accumulator_use = n
                    .attribute("use-accumulators")
                    .map(|value| accumulator_use(n, value))
                    .transpose()?;
                let name = n
                    .attribute("name")
                    .map(|s| component_name(n, s))
                    .transpose()?
                    .unwrap_or_default();
                check_component_namespace(n, &name, false)?;
                let policy = n
                    .attribute("on-no-match")
                    .map(|s| {
                        Ok(match s.trim() {
                            "text-only-copy" => OnNoMatch::TextOnlyCopy,
                            "shallow-copy" => OnNoMatch::ShallowCopy,
                            "deep-copy" => OnNoMatch::DeepCopy,
                            "shallow-skip" => OnNoMatch::ShallowSkip,
                            "deep-skip" => OnNoMatch::DeepSkip,
                            "fail" => OnNoMatch::Fail,
                            _ => {
                                return Err(static_error(
                                    n,
                                    "XTSE0020",
                                    "invalid on-no-match policy",
                                ));
                            }
                        })
                    })
                    .transpose()?;
                let multiple = n
                    .attribute("on-multiple-match")
                    .map(|s| match s.trim() {
                        "fail" => Ok(true),
                        "use-last" => Ok(false),
                        _ => Err(static_error(
                            n,
                            "XTSE0020",
                            "invalid on-multiple-match policy",
                        )),
                    })
                    .transpose()?;
                let warning = n
                    .attribute("warning-on-multiple-match")
                    .map(|_| boolean_attribute(n, "warning-on-multiple-match", true))
                    .transpose()?;
                let warning_no_match = n
                    .attribute("warning-on-no-match")
                    .map(|_| boolean_attribute(n, "warning-on-no-match", false))
                    .transpose()?;
                let typed = n
                    .attribute("typed")
                    .map(|value| match value.trim() {
                        "yes" | "true" | "1" => Ok(crate::mode::Typed::Required),
                        "no" | "false" | "0" => Ok(crate::mode::Typed::Untyped),
                        "unspecified" => Ok(crate::mode::Typed::Unspecified),
                        "lax" => Ok(crate::mode::Typed::Lax),
                        "strict" => Ok(crate::mode::Typed::Strict),
                        _ => Err(static_error(n, "XTSE0020", "invalid typed mode setting")),
                    })
                    .transpose()?;
                let visibility = n
                    .attribute("visibility")
                    .map(|s| match s.trim() {
                        "public" => Ok(crate::mode::Visibility::Public),
                        "private" => Ok(crate::mode::Visibility::Private),
                        "final" => Ok(crate::mode::Visibility::Final),
                        "abstract" => Err(error(n, "abstract modes require package support")),
                        _ => Err(static_error(n, "XTSE0020", "invalid mode visibility")),
                    })
                    .transpose()?;
                if name.is_empty()
                    && visibility.is_some_and(|v| v != crate::mode::Visibility::Private)
                {
                    return Err(static_error(
                        n,
                        "XTSE0020",
                        "the unnamed mode must be private",
                    ));
                }
                let entry = mode_declarations.entry(name).or_default();
                entry.policy.add(precedence, policy);
                entry.multiple.add(precedence, multiple);
                entry.visibility.add(precedence, visibility);
                entry.warning.add(precedence, warning);
                entry.warning_no_match.add(precedence, warning_no_match);
                entry.typed.add(precedence, typed);
                entry.accumulators.add(precedence, accumulator_use);
                entry
                    .streamable
                    .add(precedence, n.attribute("streamable").map(|_| false));
            }
            "strip-space" | "preserve-space" => {
                let rules = space_rules(n, n.tag_name().name() == "strip-space")?;
                for rule in &rules {
                    if sheet.space_rules.iter().any(|r| {
                        r.specificity == rule.specificity
                            && r.strip != rule.strip
                            && r.uri == rule.uri
                            && r.local == rule.local
                    }) {
                        let mut e = error(n, "conflicting whitespace declarations");
                        e.code = "XTSE0270".into();
                        return Err(e);
                    }
                }
                sheet.space_rules.extend(rules);
            }
            "param" | "variable" => {
                let mut b = binding(n, n.tag_name().name() == "param", 0)?;
                register_static(n, &mut b)?;
                let is_abstract = n.tag_name().name() == "variable"
                    && n.attribute("visibility").map(str::trim) == Some("abstract");
                match global_precedence.get(&b.name) {
                    Some(existing) if *existing == precedence => {
                        return Err(static_error(n, "XTSE0630", "duplicate global binding"));
                    }
                    Some(_) => sheet.globals.retain(|g| g.name != b.name),
                    None => {}
                }
                global_precedence.insert(b.name.clone(), precedence);
                if is_abstract {
                    // No value until a using package overrides it.
                    sheet.abstract_globals.insert(b.name.clone());
                } else {
                    sheet.globals.push(b);
                }
            }
            "template" => {
                attrs(
                    n,
                    &["match", "name", "mode", "priority", "as", "visibility"],
                )?;
                let visibility = match n.attribute("visibility").map(str::trim) {
                    None | Some("private") => "private",
                    Some("public") => "public",
                    Some("final") => "final",
                    Some("abstract") => "abstract",
                    Some(_) => {
                        return Err(static_error(n, "XTSE0020", "invalid template visibility"));
                    }
                };
                if n.attribute("visibility").is_some() && n.attribute("name").is_none() {
                    return Err(static_error(
                        n,
                        "XTSE0500",
                        "template visibility requires a name",
                    ));
                }
                let p = n
                    .attribute("match")
                    .map(|p| {
                        crate::pattern::parse(p, namespaces(n), xslt_version(n))
                            .map_err(|e| invalid_pattern_code(n, e))
                    })
                    .transpose()?;
                let id = n
                    .attribute("name")
                    .map(|s| component_name(n, s))
                    .transpose()?;
                if let Some(id) = &id {
                    check_component_namespace(n, id, true)?;
                }
                if p.is_none() && id.is_none() {
                    return Err(static_error(
                        n,
                        "XTSE0500",
                        "template requires match or name",
                    ));
                }
                if let Some(id) = &id {
                    for existing in sheet.templates.iter_mut() {
                        if existing.name.as_ref() == Some(id) {
                            if existing.precedence == precedence {
                                return Err(static_error(
                                    n,
                                    "XTSE0660",
                                    "duplicate named template",
                                ));
                            }
                            // The importing module's template replaces the imported one.
                            existing.name = None;
                        }
                    }
                }
                let context_item = template_context_item(n, p.is_some(), id.is_some())?;
                let mut params = vec![];
                let mut content = false;
                for c in n.children() {
                    if c.is_element()
                        && c.tag_name().namespace() == Some(XSL)
                        && c.tag_name().name() == "context-item"
                    {
                        // Validated and compiled by `template_context_item`.
                    } else if c.is_element()
                        && c.tag_name().namespace() == Some(XSL)
                        && c.tag_name().name() == "param"
                    {
                        if content {
                            return Err(static_error(
                                c,
                                "XTSE0010",
                                "template parameters must precede the body",
                            ));
                        }
                        let b = binding(c, true, 0)?;
                        if params.iter().any(|p: &Binding| p.name == b.name) {
                            return Err(static_error(
                                c,
                                "XTSE0580",
                                "duplicate template parameter",
                            ));
                        }
                        params.push(b);
                    } else if c.is_element()
                        || c.is_text() && !xml_space(c.text().unwrap_or_default())
                    {
                        content = true;
                    }
                }
                let modes = if n.attribute("mode").map(str::trim) == Some("#all") {
                    vec!["#all".into()]
                } else {
                    n.attribute("mode")
                        .unwrap_or("#default")
                        .split_whitespace()
                        .map(|m| {
                            // A template with no match pattern is in no mode, so it uses none.
                            let resolve = if p.is_some() { mode } else { resolve_mode };
                            resolve(n, m, false).map_err(|mut e| {
                                if e.code == "XTSE0020" {
                                    e.code = "XTSE0550".into();
                                }
                                e
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?
                };
                if modes.is_empty() || modes.iter().collect::<BTreeSet<_>>().len() != modes.len() {
                    return Err(static_error(n, "XTSE0550", "empty or duplicate mode list"));
                }
                let priority = n
                    .attribute("priority")
                    .map(|s| {
                        // The priority is an xs:decimal: no exponent, INF or NaN.
                        let s = s.trim();
                        let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
                        let decimal = digits.chars().any(|c| c.is_ascii_digit())
                            && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
                            && digits.matches('.').count() <= 1;
                        if !decimal {
                            return Err(static_error(
                                n,
                                "XTSE0530",
                                "template priority must be a decimal number",
                            ));
                        }
                        s.parse::<f64>()
                            .map_err(|_| static_error(n, "XTSE0530", "invalid template priority"))
                    })
                    .transpose()?;
                if p.is_none() && (n.attribute("mode").is_some() || priority.is_some()) {
                    return Err(static_error(
                        n,
                        "XTSE0500",
                        "mode and priority require a match pattern",
                    ));
                }
                let result_type = n
                    .attribute("as")
                    .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(n)))
                    .transpose()?;
                let body = body(n, 0, true)?;
                if let Some(ty) = &result_type {
                    let unconstrained = matches!(ty.kind, crate::seqtype::Kind::Item)
                        && ty.min == 0
                        && ty.max == usize::MAX;
                    let direct = matches!(
                        body.as_slice(),
                        [Instruction::Sequence(_)] | [Instruction::Document(_)]
                    );
                    if !unconstrained
                        && !direct
                        && !element_result_body(&body)
                        && !raw_result_body(&body)
                    {
                        return Err(error(
                            n,
                            "this template result constructor requires raw XDM sequence collection",
                        ));
                    }
                }
                sheet.templates.push(Template {
                    context_item,
                    visibility,
                    pattern: p,
                    modes,
                    priority,
                    name: id,
                    params,
                    result_type,
                    body,
                    precedence,
                });
            }
            "output" => {
                attrs(
                    n,
                    &[
                        "name",
                        "method",
                        "omit-xml-declaration",
                        "encoding",
                        "indent",
                        "normalization-form",
                        "version",
                        "doctype-public",
                        "doctype-system",
                        "html-version",
                        "media-type",
                        "include-content-type",
                        "escape-uri-attributes",
                        "undeclare-prefixes",
                        "byte-order-mark",
                        "standalone",
                        "cdata-section-elements",
                        "suppress-indentation",
                        "item-separator",
                        "build-tree",
                        "use-character-maps",
                    ],
                )?;
                let id = n
                    .attribute("name")
                    .map(|name| component_name(n, name))
                    .transpose()?
                    .unwrap_or_default();
                let group = output_properties.entry(id).or_default();
                if let Some(names) = n.attribute("use-character-maps") {
                    group.character_maps.extend(
                        names
                            .split_whitespace()
                            .map(|name| component_name(n, name))
                            .collect::<Result<Vec<_>, _>>()?,
                    );
                }
                if let Some(names) = n.attribute("suppress-indentation") {
                    for name in names.split_whitespace() {
                        let mut expanded = component_name(n, name)?;
                        if !name.contains(':')
                            && !name.starts_with("Q{")
                            && let Some(uri) = n.lookup_namespace_uri(None)
                        {
                            expanded = format!("Q{{{uri}}}{name}");
                        }
                        if !group.suppress_indentation.contains(&expanded) {
                            group.suppress_indentation.push(expanded);
                        }
                    }
                }
                if let Some(names) = n.attribute("cdata-section-elements") {
                    let all = &mut group.cdata_elements;
                    for name in names.split_whitespace() {
                        let mut expanded = component_name(n, name)?;
                        if !name.contains(':')
                            && !name.starts_with("Q{")
                            && let Some(uri) = n.lookup_namespace_uri(None)
                        {
                            expanded = format!("Q{{{uri}}}{name}");
                        }
                        if !all.contains(&expanded) {
                            all.push(expanded);
                        }
                    }
                }
                empty(n)?;
                for attribute in n
                    .attributes()
                    .filter(|attribute| attribute.namespace().is_none())
                {
                    let name = attribute.name();
                    if [
                        "name",
                        "use-character-maps",
                        "cdata-section-elements",
                        "suppress-indentation",
                        "use-when",
                        "expand-text",
                        "default-mode",
                        "exclude-result-prefixes",
                        "xpath-default-namespace",
                    ]
                    .contains(&name)
                    {
                        continue;
                    }
                    let value = match name {
                        "indent"
                        | "omit-xml-declaration"
                        | "byte-order-mark"
                        | "include-content-type"
                        | "escape-uri-attributes"
                        | "undeclare-prefixes" => {
                            if boolean_attribute(n, name, false)? {
                                "yes".into()
                            } else {
                                "no".into()
                            }
                        }
                        "standalone" => match standalone(n)? {
                            Some(true) => "yes",
                            Some(false) => "no",
                            None => "omit",
                        }
                        .into(),
                        "encoding" => crate::result::Encoding::parse(attribute.value().trim())
                            .map_or_else(
                                || attribute.value().trim().to_ascii_lowercase(),
                                |encoding| encoding.name().to_owned(),
                            ),
                        "html-version" => {
                            let value = attribute.value().trim();
                            let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
                            let mut parts = unsigned.split('.');
                            let integer = parts.next().unwrap_or_default();
                            let fraction = parts.next();
                            if parts.next().is_some()
                                || (integer.is_empty() && fraction.is_none_or(str::is_empty))
                                || !integer.bytes().all(|b| b.is_ascii_digit())
                                || fraction.is_some_and(|s| !s.bytes().all(|b| b.is_ascii_digit()))
                            {
                                return Err(static_error(n, "XTSE0020", "invalid html-version"));
                            }
                            value.to_owned()
                        }
                        _ => attribute.value().trim().to_owned(),
                    };
                    match group.properties.get_mut(name) {
                        Some(previous) if previous.precedence > precedence => {}
                        Some(previous) if previous.precedence == precedence => {
                            if previous.value != value {
                                previous.conflict = Some(static_error(
                                    n,
                                    "XTSE1560",
                                    format!("conflicting output property: {name}"),
                                ));
                            }
                        }
                        _ => {
                            group.properties.insert(
                                name.to_owned(),
                                OutputProperty {
                                    precedence,
                                    value,
                                    conflict: None,
                                },
                            );
                        }
                    }
                }
            }
            "include" => {
                let href = required(n, "href")?;
                attrs(n, &["href"])?;
                empty(n)?;
                let Some(resolver) = resolver else {
                    return Err(error(n, "xsl:include needs a resource resolver"));
                };
                if depth >= 32 {
                    return Err(static_error(
                        n,
                        "XTSE0180",
                        "stylesheet inclusion is too deep",
                    ));
                }
                let module_uri =
                    crate::uri_resolution::resolve(href, stylesheet_base_uri(n).as_deref()).ok();
                let included = resolver(module_uri.as_deref().unwrap_or(href))?;
                let included = expand_shadow_attributes(&included)?.into_owned();
                let doc = crate::parse(&included, "compile")?;
                let included_root = doc.root_element();
                if let Some(uri) = &module_uri {
                    sheet
                        .stylesheet_sources
                        .insert(uri.clone(), included.clone());
                }

                let _module =
                    enter_module(Some(module_uri.as_deref().unwrap_or(href)), n, "XTSE0180")?;
                with_module_base(module_uri, || {
                    declarations(
                        included_root,
                        &mut Declarations {
                            sheet,
                            output_properties,
                            mode_declarations,
                            functions,
                            keys,
                            attribute_sets,
                            character_maps,
                            decimal_formats,
                            counter,
                            global_precedence,
                            function_precedence,
                        },
                        Some(resolver),
                        depth + 1,
                        Some(precedence),
                    )
                })?;
            }
            "decimal-format" => {
                attrs(
                    n,
                    &[
                        "name",
                        "decimal-separator",
                        "grouping-separator",
                        "infinity",
                        "minus-sign",
                        "NaN",
                        "percent",
                        "per-mille",
                        "zero-digit",
                        "digit",
                        "pattern-separator",
                        "exponent-separator",
                    ],
                )?;
                empty(n)?;
                let id = match n.attribute("name") {
                    Some(name) => component_name(n, name)?,
                    None => String::new(),
                };
                let mut format = crate::format_number::Format::default();
                let single = |name: &str, target: &mut char| -> Result<(), Diagnostic> {
                    if let Some(value) = n.attribute(name) {
                        let mut chars = value.chars();
                        match (chars.next(), chars.next()) {
                            (Some(c), None) => *target = c,
                            _ => {
                                return Err(static_error(
                                    n,
                                    "XTSE0020",
                                    format!("{name} must be a single character"),
                                ));
                            }
                        }
                    }
                    Ok(())
                };
                single("decimal-separator", &mut format.decimal)?;
                single("grouping-separator", &mut format.grouping)?;
                single("minus-sign", &mut format.minus)?;
                single("percent", &mut format.percent)?;
                single("per-mille", &mut format.permille)?;
                single("zero-digit", &mut format.zero)?;
                single("digit", &mut format.digit)?;
                single("pattern-separator", &mut format.pattern_separator)?;
                single("exponent-separator", &mut format.exponent)?;
                if let Some(v) = n.attribute("infinity") {
                    format.infinity = v.into();
                }
                if let Some(v) = n.attribute("NaN") {
                    format.nan = v.into();
                }
                if !(0..10)
                    .all(|d| char::from_u32(format.zero as u32 + d).is_some_and(|c| c.is_numeric()))
                {
                    return Err(static_error(
                        n,
                        "XTSE1295",
                        "zero-digit must start a run of ten digits",
                    ));
                }
                let mut roles = format.property_chars().to_vec();
                roles.push(format.zero);
                roles.sort_unstable();
                if roles.windows(2).any(|w| w[0] == w[1]) {
                    return Err(static_error(
                        n,
                        "XTSE1300",
                        "decimal-format properties must use distinct characters",
                    ));
                }
                // Declarations conflict only at equal import precedence; a higher one wins. A used
                // package's formats belong to that package and never conflict with ours.
                let key = format!("decimal-format:{id}");
                let conflict_key = format!("decimal-conflict:{id}");
                let in_package = IN_USED_PACKAGE.with(std::cell::Cell::get) > 0;
                match (
                    global_precedence.get(&key).copied(),
                    decimal_formats.get(&id),
                ) {
                    (Some(old), Some(existing)) if old == precedence && *existing != format => {
                        // An error only if nothing of higher precedence overrides it later.
                        if !in_package {
                            global_precedence.insert(conflict_key, precedence);
                        }
                    }
                    (Some(old), Some(_)) if old > precedence || in_package => {}
                    _ => {
                        if global_precedence
                            .get(&conflict_key)
                            .is_some_and(|conflict| *conflict < precedence)
                        {
                            global_precedence.remove(&conflict_key);
                        }
                        global_precedence.insert(key, precedence);
                        decimal_formats.insert(id, format);
                    }
                }
            }
            "character-map" => {
                attrs(n, &["name", "use-character-maps"])?;
                let id = component_name(
                    n,
                    n.attribute("name").ok_or_else(|| {
                        static_error(n, "XTSE0010", "character-map requires a name")
                    })?,
                )?;
                // The same name at a higher import precedence replaces the earlier map; only
                // two maps of equal precedence collide.
                let precedence_key = format!("character-map:{id}");
                let earlier = global_precedence.get(&precedence_key).copied();
                if earlier == Some(precedence) {
                    return Err(static_error(n, "XTSE1580", "duplicate character map"));
                }
                let outranked = earlier.is_some_and(|earlier| earlier > precedence);
                if !outranked {
                    global_precedence.insert(precedence_key, precedence);
                }
                let uses = n
                    .attribute("use-character-maps")
                    .map(|s| set_names(n, s))
                    .transpose()?
                    .unwrap_or_default();
                let mut entries = vec![];
                for c in n.children() {
                    if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
                        return Err(static_error(
                            c,
                            "XTSE0010",
                            "unexpected text in xsl:character-map",
                        ));
                    }
                    if !c.is_element() {
                        continue;
                    }
                    if c.tag_name().namespace() != Some(XSL)
                        || c.tag_name().name() != "output-character"
                    {
                        return Err(static_error(c, "XTSE0010", "expected xsl:output-character"));
                    }
                    attrs(c, &["character", "string"])?;
                    let mut chars = required(c, "character")?.chars();
                    let (Some(ch), None) = (chars.next(), chars.next()) else {
                        return Err(static_error(
                            c,
                            "XTSE0020",
                            "character must be a single character",
                        ));
                    };
                    entries.push((ch, required(c, "string")?.to_owned()));
                }
                if !outranked {
                    character_maps.insert(id, (uses, entries));
                }
            }
            "attribute-set" => {
                attrs(
                    n,
                    &["name", "use-attribute-sets", "visibility", "streamable"],
                )?;
                let id = component_name(
                    n,
                    n.attribute("name").ok_or_else(|| {
                        static_error(n, "XTSE0010", "attribute-set requires a name")
                    })?,
                )?;
                let uses = n
                    .attribute("use-attribute-sets")
                    .map(|s| set_names(n, s))
                    .transpose()?
                    .unwrap_or_default();
                let content = body(n, 1, false)?;
                if content
                    .iter()
                    .any(|i| !matches!(i, Instruction::Attribute(..)))
                {
                    return Err(static_error(
                        n,
                        "XTSE0010",
                        "attribute sets may only contain xsl:attribute",
                    ));
                }
                let entry = attribute_sets.entry(id).or_default();
                entry.uses.extend(uses);
                entry.body.extend(content);
            }
            "key" => {
                attrs(
                    n,
                    &["name", "match", "use", "collation", "composite", "version"],
                )?;
                let id = component_name(
                    n,
                    n.attribute("name")
                        .ok_or_else(|| static_error(n, "XTSE0010", "key requires a name"))?,
                )?;
                let composite = boolean_attribute(n, "composite", false)?;
                let collation_uri = n
                    .attribute("collation")
                    .map(|uri| uri.trim().to_owned())
                    .or_else(|| default_collation(n))
                    .unwrap_or_else(|| {
                        "http://www.w3.org/2005/xpath-functions/collation/codepoint".into()
                    });
                let collation = crate::collation::Collation::parse(&collation_uri)
                    .map_err(|_| static_error(n, "XTSE1210", "unsupported key collation"))?;
                if let Some(previous) = keys.get(&id).and_then(|definitions| definitions.first()) {
                    if previous.composite != composite {
                        return Err(static_error(
                            n,
                            "XTSE1222",
                            "key declarations disagree on composite",
                        ));
                    }
                    if previous.collation_uri != collation_uri {
                        return Err(static_error(
                            n,
                            "XTSE1220",
                            "key declarations disagree on collation",
                        ));
                    }
                }
                let pattern = n
                    .attribute("match")
                    .ok_or_else(|| static_error(n, "XTSE0010", "key requires a match pattern"))?;
                let branches = crate::pattern::parse(pattern, namespaces(n), xslt_version(n))?;
                let preserve_space = n
                    .ancestors()
                    .filter_map(|ancestor| {
                        ancestor.attribute(("http://www.w3.org/XML/1998/namespace", "space"))
                    })
                    .next()
                    == Some("preserve");
                let mut has_content = false;
                for child in n.children() {
                    if child.is_element() {
                        if use_when_excludes(child)? {
                            continue;
                        }
                        if child.tag_name().namespace() == Some(XSL)
                            && child.tag_name().name() == "template"
                        {
                            return Err(static_error(
                                child,
                                "XTSE0010",
                                "xsl:template must be a top-level declaration",
                            ));
                        }
                        has_content = true;
                    } else if child.is_text()
                        && (preserve_space || !xml_space(child.text().unwrap_or_default()))
                    {
                        has_content = true;
                    }
                }
                let value = match (n.attribute("use"), has_content) {
                    (Some(select), false) => expr(n, select)?,
                    (None, true) => {
                        match function_expression(n, body(n, 1, false)?, false) {
                            Ok(expression) => expression,
                            // Content the expression converter cannot handle runs as a function.
                            Err(e) if e.code == "RUST_XSLT_UNSUPPORTED" => {
                                context_function_call(body(n, 1, false)?)
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    _ => {
                        return Err(static_error(
                            n,
                            "XTSE1205",
                            "xsl:key requires either a use attribute or a sequence constructor",
                        ));
                    }
                };
                keys.entry(id).or_default().push(xpath::KeyDefinition {
                    branches,
                    value,
                    composite,
                    collation,
                    collation_uri,
                    backwards: n
                        .ancestors()
                        .find_map(|ancestor| ancestor.attribute("version"))
                        .and_then(|version| version.parse::<f64>().ok())
                        .is_some_and(|version| version < 2.0),
                });
            }
            "function" => {
                attrs(
                    n,
                    &[
                        "name",
                        "as",
                        "visibility",
                        "override",
                        "override-extension-function",
                        "new-each-time",
                        "cache",
                    ],
                )?;
                let override_old = n
                    .attribute("override")
                    .map(|value| boolean_value(n, Some(value), true))
                    .transpose()?;
                let override_new = n
                    .attribute("override-extension-function")
                    .map(|value| boolean_value(n, Some(value), true))
                    .transpose()?;
                if override_old
                    .zip(override_new)
                    .is_some_and(|(old, new)| old != new)
                {
                    return Err(static_error(
                        n,
                        "XTSE0020",
                        "function override attributes disagree",
                    ));
                }
                boolean_attribute(n, "cache", false)?;
                if let Some(value) = n.attribute("new-each-time")
                    && value.trim() != "maybe"
                {
                    boolean_value(n, Some(value), false)?;
                }
                let id = component_name(
                    n,
                    n.attribute("name")
                        .ok_or_else(|| static_error(n, "XTSE0010", "function requires a name"))?,
                )?;
                if crate::qname::parts(&id).0.is_none_or(str::is_empty) {
                    return Err(static_error(
                        n,
                        "XTSE0740",
                        "function names need a namespace",
                    ));
                }
                check_component_namespace(n, &id, false)?;
                let result = n
                    .attribute("as")
                    .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(n)))
                    .transpose()?;
                let dynamic_visible = match n.attribute("visibility").unwrap_or("private").trim() {
                    "public" | "final" | "abstract" => true,
                    "private" | "hidden" => false,
                    _ => return Err(static_error(n, "XTSE0020", "invalid function visibility")),
                };
                let mut params: Vec<(String, Option<crate::seqtype::SequenceType>)> = vec![];
                let mut content = false;
                for c in n.children() {
                    if c.is_element()
                        && c.tag_name().namespace() == Some(XSL)
                        && c.tag_name().name() == "param"
                    {
                        if content {
                            return Err(static_error(
                                c,
                                "XTSE0010",
                                "function parameters must precede the body",
                            ));
                        }
                        attrs(c, &["name", "as", "required", "tunnel", "static", "select"])?;
                        if c.attribute("select").is_some()
                            || c.children().any(|child| {
                                child.is_element()
                                    || child.is_text()
                                        && (!xml_space(child.text().unwrap_or_default())
                                            || c.ancestors()
                                                .filter_map(|ancestor| {
                                                    ancestor.attribute((
                                                        "http://www.w3.org/XML/1998/namespace",
                                                        "space",
                                                    ))
                                                })
                                                .next()
                                                == Some("preserve"))
                            })
                        {
                            return Err(static_error(
                                c,
                                "XTSE0760",
                                "function parameters cannot have default values",
                            ));
                        }
                        if !boolean_attribute(c, "required", true)?
                            || boolean_attribute(c, "tunnel", false)?
                            || boolean_attribute(c, "static", false)?
                        {
                            return Err(static_error(
                                c,
                                "XTSE0020",
                                "invalid function parameter setting",
                            ));
                        }
                        let name = component_name(
                            c,
                            c.attribute("name").ok_or_else(|| {
                                static_error(c, "XTSE0010", "param requires a name")
                            })?,
                        )?;
                        if params.iter().any(|(p, _)| *p == name) {
                            return Err(static_error(
                                c,
                                "XTSE0580",
                                "duplicate function parameter",
                            ));
                        }
                        let ty = c
                            .attribute("as")
                            .map(|s| crate::seqtype::SequenceType::parse(s, &namespaces(c)))
                            .transpose()?;
                        empty(c)?;
                        params.push((name, ty));
                    } else if c.is_element()
                        || c.is_text() && !xml_space(c.text().unwrap_or_default())
                    {
                        content = true;
                    }
                }
                let function_instructions = body(n, 1, true)?;
                let text_result = result.as_ref().is_some_and(|ty| {
                    matches!(ty.kind, crate::seqtype::Kind::String) && ty.max == 1
                }) && can_lower_text_function(&function_instructions);
                let function_body = if can_lower_function(&function_instructions) || text_result {
                    xpath::UserFunctionBody::Expression(function_expression(
                        n,
                        function_instructions,
                        text_result,
                    )?)
                } else {
                    xpath::UserFunctionBody::Constructor(function_instructions)
                };
                let key = (id, params.len());
                if function_precedence.get(&key) == Some(&precedence) {
                    return Err(static_error(
                        n,
                        "XTSE0770",
                        "duplicate function declaration",
                    ));
                }
                function_precedence.insert(key.clone(), precedence);
                functions.insert(
                    key,
                    xpath::UserFunction {
                        params,
                        body: function_body,
                        result,
                        dynamic_visible,
                        is_abstract: n.attribute("visibility").map(str::trim) == Some("abstract"),
                    },
                );
            }
            // Declarations from a later version are ignored in forwards-compatible mode.
            _ if forwards_compatible(n) => {}
            other
                if DECLARATION_ELEMENTS.contains(&other)
                    && !matches!(other, "stylesheet" | "transform" | "package") =>
            {
                return Err(error(n, format!("unsupported declaration: {other}")));
            }
            other => {
                return Err(static_error(
                    n,
                    "XTSE0010",
                    format!("xsl:{other} is not allowed as a declaration"),
                ));
            }
        }
    }
    if inherited.is_none() && root.tag_name().name() == "package" {
        check_abstract_references(root)?;
        check_package_collisions(root)?;
        validate_exposes(root)?;
    }
    Ok(())
}
// Conservatively detect references, including inside closures and predicates.
// Dynamic evaluation is treated as a possible reference without inspecting
// the expression it will compile at run time.
fn may_reference_variable(expression: &Expr, name: &str) -> bool {
    let mut pending = vec![expression];
    while let Some(expression) = pending.pop() {
        match expression {
            Expr::Variable(found) if found == name => return true,
            Expr::Variable(_)
            | Expr::String(_)
            | Expr::Number(_)
            | Expr::Context
            | Expr::Root
            | Expr::FunctionRef(..) => {}
            Expr::For(_, a, b)
            | Expr::Let(_, a, b, _)
            | Expr::Quantified(_, _, a, b)
            | Expr::Binary(_, a, b)
            | Expr::PathMap(a, b) => pending.extend([a.as_ref(), b.as_ref()]),
            Expr::Path(base, steps) => {
                pending.push(base);
                pending.extend(steps.iter().flat_map(|step| &step.predicates));
            }
            Expr::Filter(base, expressions) | Expr::DynamicCall(base, expressions) => {
                pending.push(base);
                pending.extend(expressions);
            }
            Expr::ImplicitChildren(inner)
            | Expr::Compat(_, inner)
            | Expr::Collated(_, inner)
            | Expr::Unary(_, inner)
            | Expr::TypeOp(_, inner, _)
            | Expr::QNameCast(inner, _, _, _)
            | Expr::StaticName(inner, _, _)
            | Expr::LookupContext(inner, _)
            | Expr::ArrayCurly(inner) => pending.push(inner),
            Expr::Call(_, args) | Expr::Sequence(args) | Expr::ArraySquare(args) => {
                pending.extend(args)
            }
            Expr::If(condition, yes, no) => {
                pending.extend([condition.as_ref(), yes.as_ref(), no.as_ref()])
            }
            Expr::InlineFunction(function) => pending.push(&function.body),
            Expr::Partial(callee, args) => {
                pending.push(callee);
                pending.extend(args.iter().flatten());
            }
            Expr::MapConstructor(entries) => {
                for (key, value) in entries {
                    pending.extend([key, value]);
                }
            }
            Expr::Lookup(base, key) => {
                pending.push(base);
                pending.extend(key.iter().map(|key| key.as_ref()));
            }
            Expr::Sorted(base, keys) => {
                pending.push(base);
                for key in keys {
                    pending.extend(key.expressions());
                }
            }
            Expr::Evaluate { .. } => return true,
        }
    }
    false
}

fn can_lower_function(body: &[Instruction]) -> bool {
    body.iter().all(|instruction| match instruction {
        Instruction::Bind(Binding {
            value: BindingValue::Select(_),
            ..
        })
        | Instruction::Sequence(_) => true,
        Instruction::Bind(Binding {
            value: BindingValue::Raw(body),
            ..
        })
        | Instruction::Map(body)
        | Instruction::ForEach(_, _, body)
        | Instruction::If(_, body) => can_lower_function(body),
        Instruction::Choose(branches) => branches.iter().all(|(_, body)| can_lower_function(body)),
        _ => false,
    })
}

// A single value-of per execution path may be atomized directly only when
// the function's declared result is an optional/single xs:string. No caller can
// observe the intermediate text-node identity in that case.
fn can_lower_text_function(body: &[Instruction]) -> bool {
    let mut results = 0;
    for instruction in body {
        match instruction {
            Instruction::Bind(Binding {
                value: BindingValue::Select(_),
                ..
            }) => {}
            Instruction::Bind(Binding {
                value: BindingValue::Raw(body),
                ..
            }) if can_lower_function(body) => {}
            Instruction::Value(_, None, None) => results += 1,
            Instruction::If(_, body) if can_lower_text_function(body) => results += 1,
            Instruction::Choose(branches)
                if branches
                    .iter()
                    .all(|(_, body)| can_lower_text_function(body)) =>
            {
                results += 1
            }
            _ => return false,
        }
        if results > 1 {
            return false;
        }
    }
    true
}

// Lower pure sequence constructors into XPath expressions. Branch-local
// bindings remain scoped to their branch, and bindings affect only what follows.
fn function_expression(
    n: Node<'_, '_>,
    body: Vec<Instruction>,
    text_result: bool,
) -> Result<Expr, Diagnostic> {
    fn append(head: Expr, tail: Expr) -> Expr {
        if matches!(&tail, Expr::Sequence(items) if items.is_empty()) {
            head
        } else {
            Expr::Sequence(vec![head, tail])
        }
    }
    let mut tail = Expr::Sequence(vec![]);
    for instruction in body.into_iter().rev() {
        tail = match instruction {
            Instruction::Bind(Binding {
                name,
                value: BindingValue::Select(select),
                ty,
                ..
            }) => {
                let select = match ty {
                    Some(ty) => Expr::TypeOp("variable".into(), Box::new(select), ty),
                    None => select,
                };
                let unused = !may_reference_variable(&tail, &name);
                Expr::Let(name, Box::new(select), Box::new(tail), unused)
            }
            Instruction::Bind(Binding {
                name,
                value: BindingValue::Raw(body),
                ty,
                ..
            }) => {
                // Lower only constructors that preserve their original XDM items.
                // Node-creating instructions use the constructor runtime instead.
                let select = function_expression(n, body, false)?;
                let select = match ty {
                    Some(ty) => Expr::TypeOp("variable".into(), Box::new(select), ty),
                    None => select,
                };
                let unused = !may_reference_variable(&tail, &name);
                Expr::Let(name, Box::new(select), Box::new(tail), unused)
            }
            Instruction::Sequence(expression) => append(expression, tail),
            Instruction::Value(expression, None, None) if text_result => {
                append(Expr::Call("\0xslt-value-of".into(), vec![expression]), tail)
            }
            Instruction::Map(body) => {
                let maps = function_expression(n, body, false)?;
                append(Expr::Call("\0xslt-map".into(), vec![maps]), tail)
            }
            Instruction::ForEach(select, sorts, body) => {
                let select = if sorts.is_empty() {
                    select
                } else {
                    Expr::Sorted(Box::new(select), sorts)
                };
                let body = function_expression(n, body, false)?;
                append(
                    Expr::Binary("instruction-map".into(), Box::new(select), Box::new(body)),
                    tail,
                )
            }
            Instruction::If(test, body) => append(
                Expr::If(
                    Box::new(test),
                    Box::new(function_expression(n, body, text_result)?),
                    Box::new(Expr::Sequence(vec![])),
                ),
                tail,
            ),
            Instruction::Choose(branches) => {
                let mut choice = Expr::Sequence(vec![]);
                for (test, branch) in branches.into_iter().rev() {
                    let result = function_expression(n, branch, text_result)?;
                    choice = match test {
                        Some(test) => Expr::If(Box::new(test), Box::new(result), Box::new(choice)),
                        None => result,
                    };
                }
                append(choice, tail)
            }
            _ => {
                return Err(error(
                    n,
                    "unsupported instruction in expression-based sequence constructor",
                ));
            }
        };
    }
    Ok(tail)
}

/// Compile the optional `xsl:context-item` that must be the first element child of a template.
/// Kept out of line so the recursive module compiler's stack frame stays small.
#[inline(never)]
fn template_context_item(
    template: Node<'_, '_>,
    has_match: bool,
    has_name: bool,
) -> Result<Option<Box<ContextItem>>, Diagnostic> {
    let is_decl = |c: &Node<'_, '_>| {
        c.is_element()
            && c.tag_name().namespace() == Some(XSL)
            && c.tag_name().name() == "context-item"
    };
    let mut elements = template.children().filter(|c| c.is_element());
    let first = elements.next();
    if elements.any(|c| is_decl(&c)) {
        return Err(static_error(
            template,
            "XTSE0010",
            "xsl:context-item must be the first child of xsl:template",
        ));
    }
    let Some(decl) = first.filter(is_decl) else {
        return Ok(None);
    };
    if let Some(extra) = decl
        .attributes()
        .find(|a| a.namespace().is_none() && !matches!(a.name(), "as" | "use"))
    {
        return Err(static_error(
            decl,
            "XTSE0090",
            format!("invalid xsl:context-item attribute: {}", extra.name()),
        ));
    }
    attrs(decl, &["as", "use"])?;
    // Only whitespace may precede the declaration.
    if template
        .children()
        .take_while(|c| c != &decl)
        .any(|c| c.is_text() && !xml_space(c.text().unwrap_or_default()))
    {
        return Err(static_error(
            decl,
            "XTSE0010",
            "xsl:context-item must be the first child of xsl:template",
        ));
    }
    if decl
        .children()
        .any(|c| c.is_element() || c.is_text() && !xml_space(c.text().unwrap_or_default()))
    {
        return Err(static_error(
            decl,
            "XTSE0260",
            "xsl:context-item must be empty",
        ));
    }
    let usage = match decl.attribute("use").map(str::trim) {
        None | Some("optional") => ContextUse::Optional,
        Some("required") => ContextUse::Required,
        Some("absent") => ContextUse::Absent,
        Some(_) => {
            return Err(static_error(
                decl,
                "XTSE0020",
                "invalid xsl:context-item use value",
            ));
        }
    };
    let ty = match decl.attribute("as") {
        Some(text) => {
            let ty = crate::seqtype::SequenceType::parse(text, &namespaces(decl))?;
            // The attribute is an item type: occurrence indicators are not allowed.
            if (ty.min, ty.max) != (1, 1) {
                return Err(static_error(
                    decl,
                    "XTSE0020",
                    "xsl:context-item as must be an item type",
                ));
            }
            Some(ty)
        }
        None => None,
    };
    if usage == ContextUse::Absent && ty.is_some() {
        return Err(static_error(
            decl,
            "XTSE3088",
            "xsl:context-item with use=\"absent\" cannot have an as attribute",
        ));
    }
    if usage == ContextUse::Absent && has_match && !has_name {
        // A template that is only reachable by matching always receives a context item.
        return Err(static_error(
            decl,
            "XTSE0020",
            "use=\"absent\" conflicts with a match pattern",
        ));
    }
    Ok(Some(Box::new(ContextItem { ty, usage })))
}

/// Is this a valid `package-version`: digits separated by dots, optionally followed by `-` and an
/// NCName? A `use-package` version range may also use `*` for a component and end in `+`.
fn valid_package_version(version: &str, range: bool) -> bool {
    if range && version.contains(',') {
        return version
            .split(',')
            .all(|item| valid_package_version(item.trim(), true));
    }
    if range && let Some((low, high)) = version.split_once(" to ") {
        return valid_package_version(low.trim(), false)
            && valid_package_version(high.trim(), false);
    }
    if range && version == "*" {
        return true;
    }
    let (numbers, suffix) = match version.split_once('-') {
        Some((numbers, suffix)) => (numbers, Some(suffix)),
        None => (version, None),
    };
    let numbers = if range {
        numbers.strip_suffix('+').unwrap_or(numbers)
    } else {
        numbers
    };
    let parts: Vec<&str> = numbers.split('.').collect();
    let numeric = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    parts
        .iter()
        .enumerate()
        .all(|(i, part)| numeric(part) || (range && *part == "*" && i == parts.len() - 1))
        && suffix.is_none_or(crate::qname::xml_ncname)
}
/// A component declared in the package being compiled.
#[derive(Clone)]
struct DeclaredComponent {
    kind: &'static str,
    /// `Q{uri}local`, or just `local` for no namespace.
    name: String,
    arity: Option<usize>,
    visibility: Option<String>,
    /// Parameter, result and context-item types: an override must match the original.
    signature: Signature,
}
/// A parsed `names` entry of `xsl:expose`: `None` matches anything.
struct NamePattern {
    uri: Option<String>,
    local: Option<String>,
    arity: Option<usize>,
}
struct ExposeRule {
    component: String,
    patterns: Vec<NamePattern>,
    visibility: String,
}
thread_local! {
    static DECLARED: std::cell::RefCell<Vec<DeclaredComponent>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static EXPOSES: std::cell::RefCell<Vec<ExposeRule>> =
        const { std::cell::RefCell::new(Vec::new()) };
}
fn split_name(name: &str) -> (Option<String>, String) {
    match name
        .strip_prefix("Q{")
        .and_then(|rest| rest.split_once('}'))
    {
        Some((uri, local)) => (Some(uri.to_owned()), local.to_owned()),
        None => (None, name.to_owned()),
    }
}
/// One `xsl:param` of a template or function: name, declared type and whether it is required.
#[derive(Clone, PartialEq, Eq)]
struct SignatureParam {
    name: String,
    ty: String,
    required: bool,
}
/// The parts of a component an override must preserve.
#[derive(Clone, PartialEq, Eq)]
struct Signature {
    /// The result type, context item and, for functions, determinism.
    fixed: String,
    positional: bool,
    ordinary: Vec<SignatureParam>,
    tunnel: Vec<SignatureParam>,
}
impl Signature {
    /// May `other` override a component with this signature? A template override keeps every
    /// ordinary parameter, may add optional ones, and must agree on any tunnel parameter it names;
    /// function parameters are positional and must match exactly.
    fn accepts_override(&self, other: &Signature) -> bool {
        if self.fixed != other.fixed {
            return false;
        }
        if self.positional {
            return self.ordinary.len() == other.ordinary.len()
                && self
                    .ordinary
                    .iter()
                    .zip(&other.ordinary)
                    .all(|(a, b)| a.ty == b.ty);
        }
        let by_name =
            |list: &[SignatureParam], name: &str| list.iter().find(|p| p.name == name).cloned();
        self.ordinary
            .iter()
            .all(|p| by_name(&other.ordinary, &p.name).is_some_and(|q| q.ty == p.ty))
            && other
                .ordinary
                .iter()
                .all(|q| by_name(&self.ordinary, &q.name).is_some() || !q.required)
            && other.tunnel.iter().all(|q| {
                by_name(&self.tunnel, &q.name).is_none_or(|p| p.ty == q.ty)
                    && by_name(&self.ordinary, &q.name).is_none()
            })
    }
}
fn component_signature(n: Node<'_, '_>, kind: &str) -> Signature {
    let squash = |text: &str| text.split_whitespace().collect::<Vec<_>>().join("");
    let attr = |n: Node<'_, '_>, name: &str| squash(n.attribute(name).unwrap_or(""));
    let yes = |n: Node<'_, '_>, name: &str| {
        matches!(n.attribute(name).map(str::trim), Some("yes" | "true" | "1"))
    };
    let mut ordinary = vec![];
    let mut tunnel = vec![];
    for p in n.children().filter(|c| {
        c.is_element() && c.tag_name().namespace() == Some(XSL) && c.tag_name().name() == "param"
    }) {
        let param = SignatureParam {
            name: attr(p, "name"),
            ty: attr(p, "as"),
            required: yes(p, "required"),
        };
        if yes(p, "tunnel") {
            tunnel.push(param);
        } else {
            ordinary.push(param);
        }
    }
    let (fixed, positional) = match kind {
        "function" => (
            format!(
                "as{}new-each-time={}",
                attr(n, "as"),
                attr(n, "new-each-time")
            ),
            true,
        ),
        "template" => {
            let context = n
                .children()
                .find(|c| {
                    c.is_element()
                        && c.tag_name().namespace() == Some(XSL)
                        && c.tag_name().name() == "context-item"
                })
                .map(|c| (attr(c, "as"), attr(c, "use")))
                .unwrap_or_default();
            (
                format!("as{};ctx={}/{}", attr(n, "as"), context.0, context.1),
                false,
            )
        }
        "variable" | "param" => (format!("v:as{}", attr(n, "as")), false),
        _ => (String::new(), false),
    };
    Signature {
        fixed,
        positional,
        ordinary,
        tunnel,
    }
}
/// Note the component a top-level declaration defines, and check it against used packages.
fn record_declared(n: Node<'_, '_>, overriding: bool) -> Result<(), Diagnostic> {
    let kind = match n.tag_name().name() {
        "template" => "template",
        "function" => "function",
        "variable" => "variable",
        "param" => "param",
        "attribute-set" => "attribute-set",
        "mode" => "mode",
        _ => return Ok(()),
    };
    let name = match n.attribute("name") {
        Some(name) => match component_name(n, name) {
            Ok(name) => name,
            Err(_) => return Ok(()),
        },
        // The unnamed mode is declared by an xsl:mode with no name.
        None if kind == "mode" => String::new(),
        None => return Ok(()),
    };
    let arity = (kind == "function").then(|| {
        n.children()
            .filter(|c| {
                c.is_element()
                    && c.tag_name().namespace() == Some(XSL)
                    && c.tag_name().name() == "param"
            })
            .count()
    });
    let visibility = n.attribute("visibility").map(|v| v.trim().to_owned());
    let component = DeclaredComponent {
        kind,
        name,
        arity,
        visibility,
        signature: component_signature(n, kind),
    };
    check_against_exports(n, &component, overriding)?;
    DECLARED.with(|declared| declared.borrow_mut().push(component));
    Ok(())
}
fn parse_name_pattern(n: Node<'_, '_>, text: &str, kind: &str) -> Result<NamePattern, Diagnostic> {
    let (text, arity) = match text.rsplit_once('#') {
        Some((name, arity)) => {
            // Only functions are identified by arity.
            let arity: usize = arity
                .parse()
                .map_err(|_| static_error(n, "XTSE0020", "invalid arity in xsl:expose names"))?;
            if kind != "function" && kind != "*" {
                return Err(static_error(
                    n,
                    "XTSE3020",
                    "only functions have an arity in xsl:expose names",
                ));
            }
            (name, Some(arity))
        }
        None => (text, None),
    };
    if text == "*" {
        return Ok(NamePattern {
            uri: None,
            local: None,
            arity,
        });
    }
    if let Some(local) = text.strip_prefix("*:") {
        return Ok(NamePattern {
            uri: None,
            local: Some(local.to_owned()),
            arity,
        });
    }
    if let Some(uri) = text.strip_prefix("Q{").and_then(|r| r.strip_suffix("}*")) {
        return Ok(NamePattern {
            uri: Some(uri.to_owned()),
            local: None,
            arity,
        });
    }
    if let Some(prefix) = text.strip_suffix(":*") {
        let uri = n
            .lookup_namespace_uri(Some(prefix))
            .ok_or_else(|| static_error(n, "XTSE0020", "undeclared prefix in xsl:expose names"))?;
        return Ok(NamePattern {
            uri: Some(uri.to_owned()),
            local: None,
            arity,
        });
    }
    let (uri, local) = split_name(&component_name(n, text)?);
    Ok(NamePattern {
        uri: Some(uri.unwrap_or_default()),
        local: Some(local),
        arity,
    })
}
fn record_expose(n: Node<'_, '_>) -> Result<(), Diagnostic> {
    let component = n.attribute("component").map(str::trim).unwrap_or("*");
    if !matches!(
        component,
        "template" | "function" | "variable" | "attribute-set" | "mode" | "*"
    ) {
        return Err(static_error(n, "XTSE0020", "invalid xsl:expose component"));
    }
    let visibility = required(n, "visibility")?.trim();
    if !matches!(visibility, "public" | "private" | "final" | "abstract") {
        return Err(static_error(n, "XTSE0020", "invalid xsl:expose visibility"));
    }
    let patterns = required(n, "names")?
        .split_whitespace()
        .map(|text| parse_name_pattern(n, text, component))
        .collect::<Result<Vec<_>, _>>()?;
    EXPOSES.with(|rules| {
        rules.borrow_mut().push(ExposeRule {
            component: component.to_owned(),
            patterns,
            visibility: visibility.to_owned(),
        });
    });
    Ok(())
}
/// A component a used package makes available, with the visibility the using package sees.
#[derive(Clone)]
struct ExportedComponent {
    kind: &'static str,
    name: String,
    arity: Option<usize>,
    /// What the used package exports, before any xsl:accept of the using package.
    original: String,
    signature: Signature,
    visibility: String,
    package: usize,
}
thread_local! {
    /// Fingerprints of the packages already loaded in this compilation.
    static LOADED_PACKAGES: std::cell::RefCell<Vec<u64>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static EXPORTS: std::cell::RefCell<Vec<ExportedComponent>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static PACKAGES_SEEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Exports with a package id above this belong to the packages the current module uses.
    static EXPORT_SCOPE_START: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The package id each xsl:use-package element loaded, by module fingerprint and position.
    static USE_PACKAGE_IDS: std::cell::RefCell<std::collections::BTreeMap<(u64, usize), usize>> =
        const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}
fn matches_export(
    export: &ExportedComponent,
    kind: &str,
    name: &str,
    arity: Option<usize>,
) -> bool {
    export.kind == kind && export.name == name && export.arity == arity
}
/// Check a top-level declaration of the using package against what used packages export.
/// Declaring an exposed component outside xsl:override is a conflict (XTSE3050); inside
/// xsl:override the component must exist (XTSE3058) and be overridable (XTSE3060).
fn check_against_exports(
    n: Node<'_, '_>,
    component: &DeclaredComponent,
    overriding: bool,
) -> Result<(), Diagnostic> {
    let scope_start = EXPORT_SCOPE_START.with(std::cell::Cell::get);
    let matches: Vec<ExportedComponent> = EXPORTS.with(|exports| {
        exports
            .borrow()
            .iter()
            .filter(|e| e.package > scope_start)
            .filter(|e| matches_export(e, component.kind, &component.name, component.arity))
            .cloned()
            .collect()
    });
    if overriding {
        if matches.is_empty() {
            return Err(static_error(
                n,
                "XTSE3058",
                format!("there is no component {} to override", component.name),
            ));
        }
        if matches
            .iter()
            .all(|e| matches!(e.original.as_str(), "private" | "final" | "hidden"))
        {
            return Err(static_error(
                n,
                "XTSE3060",
                format!("the component {} cannot be overridden", component.name),
            ));
        }
        if matches
            .iter()
            .filter(|e| matches!(e.original.as_str(), "public" | "abstract"))
            .any(|e| !e.signature.accepts_override(&component.signature))
        {
            return Err(static_error(
                n,
                "XTSE3070",
                format!(
                    "the override of {} does not match the component's signature",
                    component.name
                ),
            ));
        }
    } else if matches
        .iter()
        .any(|e| matches!(e.visibility.as_str(), "public" | "final" | "abstract"))
    {
        return Err(static_error(
            n,
            "XTSE3050",
            format!(
                "the component {} is also declared by a used package",
                component.name
            ),
        ));
    }
    Ok(())
}
/// Check the package's `xsl:expose` declarations against the components it declared: a name must
/// match a component of the right kind, and visibility can only be reduced. Then record what the
/// package exports, with the visibility its exposures give each component.
fn validate_exposes(root: Node<'_, '_>) -> Result<(), Diagnostic> {
    let rank = |visibility: &str| match visibility {
        "private" => 0,
        "final" => 1,
        "public" => 2,
        _ => 3,
    };
    let declared = DECLARED.with(|d| d.borrow().clone());
    let rules = EXPOSES.with(|r| std::mem::take(&mut *r.borrow_mut()));
    let mut effective: Vec<String> = declared
        .iter()
        // A global parameter is public unless it says otherwise; other components are private.
        .map(|c| {
            c.visibility.clone().unwrap_or_else(|| {
                if c.kind == "param" {
                    "public"
                } else {
                    "private"
                }
                .into()
            })
        })
        .collect();
    for rule in &rules {
        // component="*" can only be paired with names="*".
        if rule.component == "*"
            && rule
                .patterns
                .iter()
                .any(|p| p.local.is_some() || p.arity.is_some())
        {
            return Err(static_error(
                root,
                "XTSE3022",
                "xsl:expose with component=\"*\" cannot name specific components",
            ));
        }
    }
    for rule in rules {
        // Components named explicitly are checked; wildcards only adjust what they may.
        let mut matched: Vec<usize> = vec![];
        let mut explicit: Vec<usize> = vec![];
        let mut missing: Option<Diagnostic> = None;
        for pattern in &rule.patterns {
            let found: Vec<usize> = declared
                .iter()
                .enumerate()
                .filter(|(_, c)| {
                    // Parameters are not variables for the purpose of xsl:expose.
                    (rule.component == "*" && c.kind != "param") || rule.component == c.kind
                })
                .filter(|(_, c)| {
                    let (uri, local) = split_name(&c.name);
                    pattern
                        .uri
                        .as_ref()
                        .is_none_or(|u| *u == uri.clone().unwrap_or_default())
                        && pattern.local.as_ref().is_none_or(|l| *l == local)
                        && pattern.arity.is_none_or(|a| c.arity == Some(a))
                })
                .map(|(index, _)| index)
                .collect();
            let wildcard = pattern.local.is_none();
            if found.is_empty() && !wildcard {
                missing.get_or_insert_with(|| {
                    static_error(
                        root,
                        "XTSE3020",
                        "xsl:expose names a component the package does not declare",
                    )
                });
            }
            if !wildcard {
                explicit.extend(found.iter().copied());
            }
            matched.extend(found);
        }
        if rule.visibility == "abstract" {
            // Only a component declared abstract can be exposed as abstract.
            let not_abstract = matched
                .iter()
                .map(|&i| &declared[i])
                .filter(|c| c.visibility.as_deref() != Some("abstract"))
                .collect::<Vec<_>>();
            if !not_abstract.is_empty() {
                let any_declared = not_abstract.iter().any(|c| c.visibility.is_some());
                let code = if any_declared && not_abstract.iter().all(|c| c.kind != "mode") {
                    "XTSE3010"
                } else {
                    "XTSE3025"
                };
                return Err(static_error(
                    root,
                    code,
                    "a component cannot be exposed as abstract unless it is declared abstract",
                ));
            }
            if let Some(error) = missing {
                return Err(error);
            }
            continue;
        }
        for &index in &explicit {
            let component = &declared[index];
            // Without a visibility attribute, xsl:expose decides; a declared one can only shrink.
            let Some(declared_visibility) = component.visibility.as_deref() else {
                continue;
            };
            if rank(&rule.visibility) > rank(declared_visibility) {
                return Err(static_error(
                    root,
                    "XTSE3010",
                    format!(
                        "xsl:expose cannot raise the visibility of {} from {declared_visibility} to {}",
                        component.name, rule.visibility
                    ),
                ));
            }
        }
        if let Some(error) = missing {
            return Err(error);
        }
        for &index in &matched {
            let may_change = match declared[index].visibility.as_deref() {
                None => true,
                Some(declared_visibility) => rank(&rule.visibility) <= rank(declared_visibility),
            };
            if may_change {
                effective[index] = rule.visibility.clone();
            }
        }
    }
    let package = PACKAGES_SEEN.with(|seen| {
        seen.set(seen.get() + 1);
        seen.get()
    });
    EXPORTS.with(|exports| {
        exports
            .borrow_mut()
            .extend(
                declared
                    .iter()
                    .zip(effective)
                    .map(|(c, visibility)| ExportedComponent {
                        kind: c.kind,
                        name: c.name.clone(),
                        arity: c.arity,
                        original: visibility.clone(),
                        signature: c.signature.clone(),
                        visibility,
                        package,
                    }),
            );
    });
    Ok(())
}
/// A name token in `xsl:accept` that is not a wildcard cannot name a component the same
/// `xsl:use-package` overrides (XTSE3051).
fn check_accept_against_overrides(use_package: Node<'_, '_>) -> Result<(), Diagnostic> {
    let is_xsl = |n: &Node<'_, '_>, name: &str| {
        n.is_element() && n.tag_name().namespace() == Some(XSL) && n.tag_name().name() == name
    };
    let overridden: Vec<(String, String, Option<usize>)> = use_package
        .children()
        .filter(|c| is_xsl(c, "override"))
        .flat_map(|o| o.children().filter(|d| d.is_element()).collect::<Vec<_>>())
        .filter(|d| d.tag_name().namespace() == Some(XSL))
        .filter_map(|d| {
            let kind = d.tag_name().name();
            let name = component_name(d, d.attribute("name")?).ok()?;
            let arity =
                (kind == "function").then(|| d.children().filter(|p| is_xsl(p, "param")).count());
            Some((kind.to_owned(), name, arity))
        })
        .collect();
    for accept in use_package.children().filter(|c| is_xsl(c, "accept")) {
        let component = accept.attribute("component").map(str::trim).unwrap_or("*");
        let Some(names) = accept.attribute("names") else {
            continue;
        };
        for token in names.split_whitespace() {
            let Ok(pattern) = parse_name_pattern(accept, token, component) else {
                continue;
            };
            let (Some(uri), Some(local)) = (&pattern.uri, &pattern.local) else {
                continue;
            };
            for (kind, name, arity) in &overridden {
                let (name_uri, name_local) = split_name(name);
                if (component == "*" || component == kind)
                    && name_uri.unwrap_or_default() == *uri
                    && name_local == *local
                    && pattern.arity.is_none_or(|a| *arity == Some(a))
                {
                    return Err(static_error(
                        accept,
                        "XTSE3051",
                        format!(
                            "xsl:accept names {token}, which the same xsl:use-package overrides"
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `xsl:accept`: change how the using package sees the used package's components. Visibility can
/// only be reduced (XTSE3040); `hidden` removes a component from the using package altogether.
fn apply_accept(c: Node<'_, '_>, package: usize) -> Result<(), Diagnostic> {
    let rank = |visibility: &str| match visibility {
        "hidden" => -1,
        "private" => 0,
        "final" => 1,
        "public" => 2,
        _ => 3,
    };
    let component = c.attribute("component").map(str::trim).unwrap_or("*");
    if !matches!(
        component,
        "template" | "function" | "variable" | "attribute-set" | "mode" | "*"
    ) {
        return Err(static_error(c, "XTSE0020", "invalid xsl:accept component"));
    }
    let visibility = required(c, "visibility")?.trim();
    if !matches!(
        visibility,
        "public" | "private" | "final" | "abstract" | "hidden"
    ) {
        return Err(static_error(c, "XTSE0020", "invalid xsl:accept visibility"));
    }
    let patterns = required(c, "names")?
        .split_whitespace()
        .map(|text| parse_name_pattern(c, text, component))
        .collect::<Result<Vec<_>, _>>()?;
    EXPORTS.with(|exports| {
        let mut exports = exports.borrow_mut();
        for pattern in &patterns {
            let wildcard = pattern.local.is_none();
            for export in exports.iter_mut().filter(|e| e.package == package) {
                if !((component == "*" && export.kind != "param") || component == export.kind) {
                    continue;
                }
                let (uri, local) = split_name(&export.name);
                let matched = pattern
                    .uri
                    .as_ref()
                    .is_none_or(|u| *u == uri.clone().unwrap_or_default())
                    && pattern.local.as_ref().is_none_or(|l| *l == local)
                    && pattern.arity.is_none_or(|a| export.arity == Some(a));
                if !matched {
                    continue;
                }
                if rank(visibility) > rank(&export.original) {
                    if wildcard {
                        continue;
                    }
                    return Err(static_error(
                        c,
                        "XTSE3040",
                        format!(
                            "xsl:accept cannot make {} more visible than {}",
                            export.name, export.original
                        ),
                    ));
                }
                export.visibility = visibility.to_owned();
            }
        }
        Ok(())
    })
}
/// Two used packages must not both make the same component visible (XTSE3050). Called once all
/// the module's xsl:accept declarations have been applied.
fn check_package_collisions(root: Node<'_, '_>) -> Result<(), Diagnostic> {
    let scope_start = EXPORT_SCOPE_START.with(std::cell::Cell::get);
    let visible =
        |e: &ExportedComponent| matches!(e.visibility.as_str(), "public" | "final" | "abstract");
    EXPORTS.with(|exports| {
        let exports = exports.borrow();
        let scoped: Vec<&ExportedComponent> = exports
            .iter()
            .filter(|e| e.package > scope_start && visible(e))
            .collect();
        for (index, first) in scoped.iter().enumerate() {
            for second in &scoped[index + 1..] {
                if first.package != second.package
                    && matches_export(second, first.kind, &first.name, first.arity)
                {
                    return Err(static_error(
                        root,
                        "XTSE3050",
                        format!(
                            "the component {} is exported by two used packages",
                            first.name
                        ),
                    ));
                }
            }
        }
        Ok(())
    })
}
/// `xsl:override` may contain only overriding templates, functions, variables, parameters and
/// attribute sets; modes, keys, accumulators and the like cannot be overridden.
/// A package that is executed (not used as a library) cannot reference abstract components.
fn check_abstract_references(root: Node<'_, '_>) -> Result<(), Diagnostic> {
    if IN_USED_PACKAGE.with(std::cell::Cell::get) > 0 {
        return Ok(());
    }
    let is_xsl = |n: Node<'_, '_>, name: &str| {
        n.is_element() && n.tag_name().namespace() == Some(XSL) && n.tag_name().name() == name
    };
    let abstract_templates: Vec<&str> = root
        .children()
        .filter(|c| {
            is_xsl(*c, "template") && c.attribute("visibility").map(str::trim) == Some("abstract")
        })
        .filter_map(|c| c.attribute("name").map(str::trim))
        .collect();
    if abstract_templates.is_empty() {
        return Ok(());
    }
    for call in root.descendants().filter(|d| is_xsl(*d, "call-template")) {
        if call
            .attribute("name")
            .is_some_and(|name| abstract_templates.contains(&name.trim()))
        {
            return Err(static_error(
                call,
                "XTSE3080",
                "a top-level package cannot reference an abstract component",
            ));
        }
    }
    Ok(())
}
fn check_override_content(over: Node<'_, '_>) -> Result<(), Diagnostic> {
    for c in over.children() {
        if c.is_text() && !xml_space(c.text().unwrap_or_default()) {
            return Err(static_error(
                c,
                "XTSE0010",
                "text is not allowed in xsl:override",
            ));
        }
        if !c.is_element() {
            continue;
        }
        let allowed = c.tag_name().namespace() == Some(XSL)
            && matches!(
                c.tag_name().name(),
                "template" | "function" | "variable" | "param" | "attribute-set"
            );
        if !allowed {
            return Err(static_error(
                c,
                "XTSE0010",
                "xsl:override may contain only xsl:template, xsl:function, xsl:variable, xsl:param and xsl:attribute-set",
            ));
        }
        if c.tag_name().name() == "template"
            && c.descendants().any(|d| {
                d.is_element()
                    && d.tag_name().namespace() == Some(XSL)
                    && d.tag_name().name() == "apply-imports"
            })
        {
            return Err(static_error(
                c,
                "XTSE3460",
                "xsl:apply-imports is not allowed in an overriding template (use xsl:next-match)",
            ));
        }
        if c.tag_name().name() == "template" && c.attribute("match").is_some() {
            // An overriding template rule must name a (non-unnamed) mode explicitly.
            let unnamed_default = default_mode(c)?.is_empty();
            let invalid = match c.attribute("mode") {
                None => unnamed_default,
                Some(modes) => modes.split_whitespace().any(|mode| {
                    matches!(mode, "#all" | "#unnamed") || mode == "#default" && unnamed_default
                }),
            };
            if invalid {
                return Err(static_error(
                    c,
                    "XTSE3440",
                    "a template rule in xsl:override must name a mode other than #all and the unnamed mode",
                ));
            }
        }
    }
    Ok(())
}
fn module_version<'a>(root: Node<'a, '_>) -> Result<&'a str, Diagnostic> {
    let version = if root.tag_name().namespace() != Some(XSL) {
        root.attribute((XSL, "version")).ok_or_else(|| {
            static_error(
                root,
                "XTSE0150",
                "simplified stylesheet requires xsl:version",
            )
        })?
    } else {
        if !matches!(
            root.tag_name().name(),
            "stylesheet" | "transform" | "package"
        ) {
            return Err(error(
                root,
                "expected xsl:stylesheet, xsl:transform or xsl:package",
            ));
        }
        if let Some(v) = root.attribute("default-validation")
            && !matches!(v.trim(), "strip" | "preserve" | "lax")
        {
            return Err(static_error(
                root,
                "XTSE1660",
                "default-validation needs a schema-aware processor",
            ));
        }
        if root.tag_name().name() == "package" {
            attrs(
                root,
                &[
                    "version",
                    "name",
                    "package-version",
                    "declared-modes",
                    "default-mode",
                    "default-validation",
                    "default-collation",
                    "input-type-annotations",
                    "id",
                ],
            )?;
            if let Some(version) = root.attribute("package-version")
                && !valid_package_version(version.trim(), false)
            {
                return Err(static_error(
                    root,
                    "XTSE0020",
                    format!("invalid package-version: {version}"),
                ));
            }
        } else {
            attrs(root, &["version"])?;
        }
        root.attribute("version").ok_or_else(|| {
            static_error(
                root,
                "XTSE0010",
                "xsl:stylesheet requires a version attribute",
            )
        })?
    };
    // The version must be a decimal number (XTSE0110).
    let trimmed = version.trim();
    let digits = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed);
    let decimal = !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        && digits.matches('.').count() <= 1
        && digits != ".";
    if !decimal {
        return Err(static_error(
            root,
            "XTSE0110",
            "the version attribute must be a decimal number",
        ));
    }
    // A version below 1.0 is accepted: it is earlier than this processor's, so the stylesheet
    // runs in backwards-compatible mode.
    Ok(version)
}

fn simplified_template(root: Node<'_, '_>, precedence: u32) -> Result<Template, Diagnostic> {
    Ok(Template {
        context_item: None,
        visibility: "private",
        pattern: Some(crate::pattern::parse(
            "/",
            namespaces(root),
            xslt_version(root),
        )?),
        modes: vec![String::new()],
        priority: None,
        name: None,
        params: vec![],
        result_type: None,
        body: body(root.document().root(), 0, false)?,
        precedence,
    })
}

pub(crate) fn compile(
    source: &str,
    resolver: Option<Resolver<'_>>,
) -> Result<Stylesheet, Diagnostic> {
    with_module_base(None, || compile_inner(source, resolver))
}
pub(crate) fn compile_with_base(
    source: &str,
    base: &str,
    resolver: Option<Resolver<'_>>,
) -> Result<Stylesheet, Diagnostic> {
    if base.contains('#') || crate::uri_resolution::resolve(base, None).is_err() {
        return Err(Diagnostic::new(
            "RUST_XSLT_INVALID_URI",
            "stylesheet URI must be an absolute URI without a fragment",
            "compile",
        ));
    }
    MODULE_STACK.with(|stack| stack.borrow_mut().clear());
    let _root = ModuleGuard(false);
    MODULE_STACK.with(|stack| stack.borrow_mut().push(base.to_owned()));
    let result = with_module_base(Some(base.to_owned()), || compile_inner(source, resolver));
    MODULE_STACK.with(|stack| stack.borrow_mut().clear());
    result
}
fn compile_inner(source: &str, resolver: Option<Resolver<'_>>) -> Result<Stylesheet, Diagnostic> {
    xpath::take_document_uris();
    STATIC_VARIABLES.with(|v| v.borrow_mut().clear());
    PRESCANNED.with(|found| found.borrow_mut().clear());
    USED_MODES.with(|used| used.borrow_mut().clear());
    SORT_KEY_FUNCTIONS.with(|list| list.borrow_mut().clear());
    ITERATE_DEPTH.with(|d| d.set(0));
    GLOBAL_CONTEXT_MODULES.with(|seen| seen.borrow_mut().clear());
    IN_USED_PACKAGE.with(|d| d.set(0));
    EXPORTS.with(|exports| exports.borrow_mut().clear());
    LOADED_PACKAGES.with(|loaded| loaded.borrow_mut().clear());
    USE_PACKAGE_IDS.with(|ids| ids.borrow_mut().clear());
    PACKAGES_SEEN.with(|seen| seen.set(0));
    EXPORT_SCOPE_START.with(|start| start.set(0));
    let source = expand_shadow_attributes(source)?;
    let source = source.as_ref();
    let doc = crate::parse(source, "compile")?;
    if resolver.is_some() {
        PRESCANNING.with(|flag| flag.set(true));
        let scanned = prescan_static(doc.root_element(), resolver, 0);
        PRESCANNING.with(|flag| flag.set(false));
        scanned?;
    }
    let root = doc.root_element();
    let simplified = root.tag_name().namespace() != Some(XSL);
    let version = module_version(root)?;
    PRINCIPAL_BC.with(|bc| bc.set(Some(version_class(version) == 1)));
    let mut sheet = Stylesheet {
        templates: vec![],
        namespace_aliases: BTreeMap::new(),
        globals: vec![],
        functions: Default::default(),
        keys: Default::default(),
        xpath_only: xpath::xpath_only_profile(),
        package: root.tag_name().namespace() == Some(XSL) && root.tag_name().name() == "package",
        global_context: None,
        abstract_globals: Default::default(),
        attribute_sets: BTreeMap::new(),
        decimal_formats: Default::default(),
        document_uris: vec![],
        stylesheet_sources: BTreeMap::new(),
        outputs: BTreeMap::new(),
        space_rules: vec![],
        default_mode: if simplified {
            String::new()
        } else {
            default_mode(root)?
        },
        modes: BTreeMap::new(),
        accumulators: BTreeMap::new(),
        omit_declaration: false,
        standalone: None,
        byte_order_mark: false,
        indent: false,
        markup: crate::result::Markup::Xml,
        escape_uri_attributes: true,
        undeclare_prefixes: false,
        include_content_type: true,
        media_type: None,
        item_separator: None,
        encoding: Default::default(),
        unsupported_encoding: None,
        normalization: Default::default(),
        cdata_elements: Default::default(),
        suppress_indentation: Default::default(),
        character_maps: Default::default(),
        char_map: Default::default(),
        doctype: None,
        text_output: false,
        backwards: version_class(version) == 1,
    };
    MODULE_BASE_URI.with(|base| {
        if let Some(uri) = base.borrow().as_ref() {
            sheet
                .stylesheet_sources
                .insert(uri.clone(), source.to_owned());
        }
    });
    let mut output_properties = BTreeMap::new();
    let mut mode_declarations = BTreeMap::new();
    let mut functions: BTreeMap<(String, usize), xpath::UserFunction> = BTreeMap::new();
    let mut keys: BTreeMap<String, Vec<xpath::KeyDefinition>> = BTreeMap::new();
    let mut attribute_sets: BTreeMap<String, AttributeSet> = BTreeMap::new();
    let mut character_maps: BTreeMap<String, CharacterMap> = BTreeMap::new();
    let mut decimal_formats: BTreeMap<String, crate::format_number::Format> = BTreeMap::new();
    let mut precedence_counter = 0u32;
    let mut global_precedence: BTreeMap<String, u32> = BTreeMap::new();
    let mut function_precedence: BTreeMap<(String, usize), u32> = BTreeMap::new();
    if simplified {
        sheet.templates.push(simplified_template(root, 0)?);
    } else {
        declarations(
            root,
            &mut Declarations {
                sheet: &mut sheet,
                output_properties: &mut output_properties,
                mode_declarations: &mut mode_declarations,
                functions: &mut functions,
                keys: &mut keys,
                attribute_sets: &mut attribute_sets,
                character_maps: &mut character_maps,
                decimal_formats: &mut decimal_formats,
                counter: &mut precedence_counter,
                global_precedence: &mut global_precedence,
                function_precedence: &mut function_precedence,
            },
            resolver,
            0,
            None,
        )?;
    }
    if sheet.package
        && !matches!(
            root.attribute("declared-modes").map(str::trim),
            Some("no" | "false" | "0")
        )
    {
        // By default a package must declare every mode its own templates and calls use.
        let principal = module_fingerprint(root);
        let undeclared = USED_MODES.with(|used| {
            used.borrow()
                .iter()
                .find(|(module, name)| {
                    *module == principal && !mode_declarations.contains_key(name)
                })
                .map(|(_, name)| name.clone())
        });
        if let Some(name) = undeclared {
            return Err(static_error(
                root,
                "XTSE3085",
                format!("the mode {name:?} is used but not declared"),
            ));
        }
    }
    if sheet.namespace_aliases.values().any(|alias| alias.conflict) {
        return Err(Diagnostic::new(
            "XTSE0810",
            "conflicting namespace aliases",
            "compile",
        ));
    }
    for (name, declarations) in mode_declarations {
        let _ = declarations.warning.resolved()?;
        let _ = declarations.warning_no_match.resolved()?;
        let _ = declarations.streamable.resolved()?;
        let typed = declarations.typed.resolved()?;
        if typed == Some(crate::mode::Typed::Strict) {
            return Err(Diagnostic::new(
                "RUST_XSLT_UNSUPPORTED",
                "strict typed modes require schema support",
                "compile",
            ));
        }
        sheet.modes.insert(
            name,
            crate::mode::Mode {
                on_no_match: declarations.policy.resolved()?,
                fail_on_multiple: declarations.multiple.resolved()?,
                visibility: declarations.visibility.resolved()?,
                typed,
                accumulators: declarations.accumulators.resolved()?,
            },
        );
    }
    for mode in sheet.modes.values() {
        if let Some(crate::mode::AccumulatorUse::Names(names)) = &mode.accumulators {
            for name in names {
                if !sheet.accumulators.contains_key(name) {
                    return Err(Diagnostic::new(
                        "XTSE3300",
                        format!("unknown accumulator: {name}"),
                        "compile",
                    ));
                }
            }
        }
    }
    for name in character_maps.keys() {
        sheet.character_maps.insert(
            name.clone(),
            resolve_character_maps(&character_maps, std::slice::from_ref(name))?,
        );
    }
    output_properties.entry(String::new()).or_default();
    for (name, group) in output_properties {
        let mut settings = crate::result::Serialization::default();
        apply_output_properties(&mut settings, &group.properties)?;
        settings.cdata_elements = std::sync::Arc::new(group.cdata_elements);
        settings.suppress_indentation = std::sync::Arc::new(group.suppress_indentation);
        settings.char_map = std::sync::Arc::new(resolve_character_maps(
            &character_maps,
            &group.character_maps,
        )?);
        sheet.outputs.insert(name, settings);
    }
    let primary = &sheet.outputs[""];
    sheet.text_output = primary.text_output;
    sheet.markup = primary.markup;
    sheet.escape_uri_attributes = primary.escape_uri_attributes;
    sheet.undeclare_prefixes = primary.undeclare_prefixes;
    sheet.include_content_type = primary.include_content_type;
    sheet.media_type = primary.media_type.clone();
    sheet.encoding = primary.encoding;
    sheet.unsupported_encoding = primary.unsupported_encoding.clone();
    sheet.normalization = primary.normalization.clone();
    sheet.omit_declaration = primary.omit_declaration;
    sheet.standalone = primary.standalone;
    sheet.byte_order_mark = primary.byte_order_mark;
    sheet.indent = primary.indent;
    sheet.item_separator = primary.item_separator.clone();
    sheet.doctype = primary.doctype.clone();
    sheet.cdata_elements = primary.cdata_elements.clone();
    sheet.suppress_indentation = primary.suppress_indentation.clone();
    sheet.char_map = primary.char_map.clone();
    for (key, function) in SORT_KEY_FUNCTIONS.with(|list| std::mem::take(&mut *list.borrow_mut())) {
        functions.insert(key, function);
    }
    sheet.functions = std::sync::Arc::new(functions);
    sheet.keys = std::sync::Arc::new(keys);
    sheet.attribute_sets = attribute_sets;
    if global_precedence
        .keys()
        .any(|key| key.starts_with("decimal-conflict:"))
    {
        return Err(Diagnostic::new(
            "XTSE1290",
            "conflicting decimal-format declarations",
            "compile",
        ));
    }
    sheet.decimal_formats = std::sync::Arc::new(decimal_formats);
    sheet.document_uris = xpath::take_document_uris();
    validate(&sheet)?;
    Ok(sheet)
}

fn validate_expression(
    e: &Expr,
    scope: &BTreeSet<String>,
    functions: &xpath::FunctionTable,
) -> Result<(), Diagnostic> {
    validate_expression_inner(e, scope, functions, false)
}
pub(crate) fn validate_dynamic_expression(
    e: &Expr,
    scope: &BTreeSet<String>,
    functions: &xpath::FunctionTable,
) -> Result<(), Diagnostic> {
    validate_expression_inner(e, scope, functions, true)
}
fn validate_expression_inner(
    e: &Expr,
    scope: &BTreeSet<String>,
    functions: &xpath::FunctionTable,
    dynamic_only: bool,
) -> Result<(), Diagnostic> {
    let mut pending = vec![e];
    while let Some(e) = pending.pop() {
        match e {
            Expr::Variable(n) if !scope.contains(n) => {
                return Err(Diagnostic::new(
                    "XPST0008",
                    format!("unknown variable: {n}"),
                    "compile",
                ));
            }
            Expr::For(name, select, body)
            | Expr::Let(name, select, body, _)
            | Expr::Quantified(_, name, select, body) => {
                validate_expression_inner(select, scope, functions, dynamic_only)?;
                let mut inner = scope.clone();
                inner.insert(name.clone());
                validate_expression_inner(body, &inner, functions, dynamic_only)?;
            }
            Expr::Path(base, steps) => {
                pending.push(base);
                for s in steps {
                    pending.extend(&s.predicates);
                }
            }
            Expr::Filter(base, ps) => {
                pending.push(base);
                pending.extend(ps);
            }
            Expr::Binary(_, a, b) | Expr::PathMap(a, b) => {
                pending.push(a);
                pending.push(b);
            }
            Expr::If(c, y, n) => {
                pending.push(c);
                pending.push(y);
                pending.push(n);
            }
            Expr::Unary(_, e)
            | Expr::TypeOp(_, e, _)
            | Expr::QNameCast(e, _, _, _)
            | Expr::StaticName(e, _, _)
            | Expr::LookupContext(e, _) => pending.push(e),
            Expr::Call(name, args) if name.starts_with("Q{") => {
                if !functions
                    .get(&(name.clone(), args.len()))
                    .is_some_and(|f| !dynamic_only || f.dynamic_visible)
                {
                    return Err(Diagnostic::new(
                        "XPST0017",
                        format!("function {name} is not available with the requested arity"),
                        "compile",
                    ));
                }
                pending.extend(args);
            }
            Expr::FunctionRef(name, arity, _) if name.starts_with("Q{") => {
                if !functions
                    .get(&(name.clone(), *arity))
                    .is_some_and(|f| !dynamic_only || f.dynamic_visible)
                {
                    return Err(Diagnostic::new(
                        "XPST0017",
                        format!("function {name} is not available with the requested arity"),
                        "compile",
                    ));
                }
            }
            Expr::Call(_, args) | Expr::Sequence(args) | Expr::ArraySquare(args) => {
                pending.extend(args)
            }
            Expr::InlineFunction(def) => {
                let mut inner = scope.clone();
                inner.extend(def.params.iter().map(|(name, _)| name.clone()));
                validate_expression_inner(&def.body, &inner, functions, dynamic_only)?;
            }
            Expr::DynamicCall(callee, args) => {
                pending.push(callee);
                pending.extend(args);
            }
            Expr::Partial(callee, slots) => {
                pending.push(callee);
                pending.extend(slots.iter().flatten());
            }
            Expr::MapConstructor(entries) => {
                for (key, value) in entries {
                    pending.push(key);
                    pending.push(value);
                }
            }
            Expr::ArrayCurly(inner) => pending.push(inner),
            Expr::Lookup(base, key) => {
                pending.push(base);
                if let Some(key) = key {
                    pending.push(key);
                }
            }
            Expr::Sorted(inner, keys) => {
                pending.push(inner);
                for key in keys {
                    pending.extend(key.expressions());
                }
            }
            Expr::Evaluate {
                xpath,
                context,
                namespace_context,
                schema_aware,
                base_uri,
                params,
                with_params,
                ..
            } => {
                pending.extend(with_params.iter().map(|e| e.as_ref()));
                pending.extend(namespace_context.iter().map(|e| e.as_ref()));
                pending.extend(schema_aware.iter().flatten());
                pending.extend(base_uri.iter().flatten());
                pending.push(xpath);
                if let Some(context) = context {
                    pending.push(context);
                }
                pending.extend(params.iter().map(|(_, e, _)| e));
            }
            _ => {}
        }
    }
    Ok(())
}

// Check lexical references even in branches that will not execute.
fn validate(sheet: &Stylesheet) -> Result<(), Diagnostic> {
    use std::collections::BTreeSet;
    type Scope = BTreeSet<String>;
    struct TemplateNames<'a> {
        named: BTreeMap<String, &'a Template>,
        attribute_sets: BTreeSet<String>,
        character_maps: BTreeSet<String>,
        backwards: bool,
        functions: &'a xpath::FunctionTable,
    }
    fn instructions(
        body: &[Instruction],
        mut scope: Scope,
        templates: &TemplateNames<'_>,
    ) -> Result<(), Diagnostic> {
        fn parts(
            es: &[Expr],
            scope: &Scope,
            templates: &TemplateNames<'_>,
        ) -> Result<(), Diagnostic> {
            for e in es {
                validate_expression(e, scope, templates.functions)?;
            }
            Ok(())
        }
        fn cname(
            n: &ComputedName,
            scope: &Scope,
            templates: &TemplateNames<'_>,
        ) -> Result<(), Diagnostic> {
            parts(&n.parts, scope, templates)?;
            if let Some(es) = &n.namespace {
                parts(es, scope, templates)?;
            }
            Ok(())
        }
        fn value(
            c: &Content,
            scope: &Scope,
            templates: &TemplateNames<'_>,
        ) -> Result<(), Diagnostic> {
            match c {
                Content::Select(e, sep) => {
                    validate_expression(e, scope, templates.functions)?;
                    parts(sep, scope, templates)
                }
                Content::Body(body, sep) => {
                    parts(sep, scope, templates)?;
                    instructions(body, scope.clone(), templates)
                }
            }
        }
        for i in body {
            match i {
                Instruction::Value(_, Some(es), _) => parts(es, &scope, templates)?,
                Instruction::Apply(_, _, keys, _) | Instruction::ForEach(_, keys, _) => {
                    for k in keys {
                        for e in k.expressions() {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                    }
                }
                _ => {}
            }
            if let Instruction::Apply(_, _, _, params)
            | Instruction::NextMatch(params)
            | Instruction::ApplyImports(params) = i
            {
                for p in params {
                    match &p.value {
                        BindingValue::Select(e) => {
                            validate_expression(e, &scope, templates.functions)?
                        }
                        BindingValue::Body(body)
                        | BindingValue::Document(body)
                        | BindingValue::Raw(body) => instructions(body, scope.clone(), templates)?,
                    }
                }
            }
            match i {
                Instruction::ComputedElement(n, _, body) => {
                    cname(n, &scope, templates)?;
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::Attribute(n, c) => {
                    cname(n, &scope, templates)?;
                    value(c, &scope, templates)?;
                }
                Instruction::AnalyzeString {
                    select,
                    regex,
                    flags,
                    matching,
                    non_matching,
                } => {
                    validate_expression(select, &scope, templates.functions)?;
                    parts(regex, &scope, templates)?;
                    parts(flags, &scope, templates)?;
                    instructions(matching, scope.clone(), templates)?;
                    instructions(non_matching, scope.clone(), templates)?;
                }
                Instruction::Iterate {
                    select,
                    params,
                    on_completion,
                    body,
                } => {
                    validate_expression(select, &scope, templates.functions)?;
                    let mut inner = scope.clone();
                    for p in params {
                        if let BindingValue::Select(e) = &p.value {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                        inner.insert(p.name.clone());
                    }
                    instructions(on_completion, inner.clone(), templates)?;
                    instructions(body, inner, templates)?;
                }
                Instruction::Number(spec) => {
                    for e in [&spec.value, &spec.select].into_iter().flatten() {
                        validate_expression(e, &scope, templates.functions)?;
                    }
                    parts(&spec.format, &scope, templates)?;
                    parts(&spec.ordinal, &scope, templates)?;
                    if let Some(value) = &spec.lang {
                        parts(value, &scope, templates)?;
                    }
                    if let Some(value) = &spec.letter_value {
                        parts(value, &scope, templates)?;
                    }
                    parts(&spec.grouping_separator, &scope, templates)?;
                    parts(&spec.grouping_size, &scope, templates)?;
                    if let Some(value) = &spec.start_at {
                        parts(value, &scope, templates)?;
                    }
                }
                Instruction::WherePopulated(body)
                | Instruction::OnEmpty(body)
                | Instruction::OnNonEmpty(body)
                | Instruction::Unescaped(body) => {
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::Populated { main, .. } => {
                    instructions(main, scope.clone(), templates)?;
                }
                Instruction::ResultDocument(spec) => {
                    for name in &spec.character_maps {
                        if !templates.character_maps.contains(name) {
                            return Err(Diagnostic::new(
                                "XTSE1590",
                                format!("unknown character map: {name}"),
                                "compile",
                            ));
                        }
                    }
                    parts(&spec.href, &scope, templates)?;
                    for value in [
                        &spec.doctype_public,
                        &spec.doctype_system,
                        &spec.indent,
                        &spec.escape_uri_attributes,
                        &spec.undeclare_prefixes,
                        &spec.include_content_type,
                        &spec.media_type,
                        &spec.omit_declaration,
                        &spec.byte_order_mark,
                        &spec.standalone,
                        &spec.encoding,
                        &spec.method,
                        &spec.output_version,
                    ]
                    .into_iter()
                    .flatten()
                    {
                        parts(value, &scope, templates)?;
                    }
                    if let Some((value, _)) = &spec.cdata {
                        parts(value, &scope, templates)?;
                    }
                    if let Some((format, _)) = &spec.format {
                        parts(format, &scope, templates)?;
                    }
                    instructions(&spec.body, scope.clone(), templates)?;
                }
                Instruction::Namespace(name, content) => {
                    parts(name, &scope, templates)?;
                    value(content, &scope, templates)?;
                }
                Instruction::Try { body, catches } => {
                    instructions(body, scope.clone(), templates)?;
                    for catch in catches {
                        let mut inner = scope.clone();
                        for name in ERROR_VARIABLES {
                            inner.insert(format!("Q{{{ERROR_NAMESPACE}}}{name}"));
                        }
                        instructions(&catch.body, inner, templates)?;
                    }
                }
                Instruction::NextIteration(params) => {
                    for p in params {
                        if let BindingValue::Select(e) = &p.value {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                    }
                }
                Instruction::Break(body) => instructions(body, scope.clone(), templates)?,
                Instruction::UseSets(names) => {
                    for name in names {
                        if !templates.attribute_sets.contains(name) {
                            return Err(Diagnostic::new(
                                "XTSE0710",
                                format!("unknown attribute set: {name}"),
                                "compile",
                            ));
                        }
                    }
                }
                Instruction::LiteralAttributes(attributes) => {
                    for (_, value) in attributes {
                        parts(value, &scope, templates)?;
                    }
                }
                Instruction::ValueBody(c)
                | Instruction::Comment(c)
                | Instruction::Message(c, ..)
                | Instruction::AssertFailure(c) => value(c, &scope, templates)?,
                Instruction::Pi(n, c) => {
                    parts(n, &scope, templates)?;
                    value(c, &scope, templates)?;
                }
                Instruction::Text(_) | Instruction::NextMatch(_) | Instruction::ApplyImports(_) => {
                }
                Instruction::TextValue(items) => parts(items, &scope, templates)?,
                Instruction::Value(e, _, _)
                | Instruction::Apply(e, _, _, _)
                | Instruction::CopyOf(e, _)
                | Instruction::Sequence(e) => validate_expression(e, &scope, templates.functions)?,
                Instruction::Bind(b) => {
                    match &b.value {
                        BindingValue::Select(e) => {
                            validate_expression(e, &scope, templates.functions)?
                        }
                        BindingValue::Body(body)
                        | BindingValue::Document(body)
                        | BindingValue::Raw(body) => instructions(body, scope.clone(), templates)?,
                    }
                    scope.insert(b.name.clone());
                }
                Instruction::Element {
                    attributes, body, ..
                } => {
                    for (_, parts) in attributes {
                        for e in parts {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                    }
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::Document(body) => instructions(body, scope.clone(), templates)?,
                Instruction::Map(body) => instructions(body, scope.clone(), templates)?,
                Instruction::MapEntry { key, body } => {
                    validate_expression(key, &scope, templates.functions)?;
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::Copy {
                    select, sets, body, ..
                } => {
                    if let Some(e) = select {
                        validate_expression(e, &scope, templates.functions)?;
                    }
                    instructions(sets, scope.clone(), templates)?;
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::ForEach(e, _, body) | Instruction::If(e, body) => {
                    validate_expression(e, &scope, templates.functions)?;
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::ForEachGroup(e, grouping, keys, body) => {
                    validate_expression(e, &scope, templates.functions)?;
                    if let Grouping::By(g, ..) | Grouping::Adjacent(g, ..) = grouping {
                        validate_expression(g, &scope, templates.functions)?;
                    }
                    if let Grouping::Starting(branches) | Grouping::Ending(branches) = grouping {
                        for branch in branches {
                            for predicate in crate::pattern::expressions(branch) {
                                validate_expression(predicate, &scope, templates.functions)?;
                            }
                        }
                    }
                    for k in keys {
                        for e in k.expressions() {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                    }
                    instructions(body, scope.clone(), templates)?;
                }
                Instruction::Choose(branches) => {
                    for (test, body) in branches {
                        if let Some(e) = test {
                            validate_expression(e, &scope, templates.functions)?;
                        }
                        instructions(body, scope.clone(), templates)?;
                    }
                }
                Instruction::Call(name, params) => {
                    let target = templates.named.get(name).ok_or_else(|| {
                        Diagnostic::new(
                            "XTSE0650",
                            format!("unknown named template: {name}"),
                            "compile",
                        )
                    })?;
                    for p in &target.params {
                        if p.required
                            && !p.tunnel
                            && !params.iter().any(|a| !a.tunnel && a.name == p.name)
                        {
                            return Err(Diagnostic::new(
                                "XTSE0690",
                                format!("required parameter not supplied: {}", p.name),
                                "compile",
                            ));
                        }
                    }
                    if !templates.backwards {
                        for p in params {
                            if !p.tunnel
                                && !target.params.iter().any(|a| !a.tunnel && a.name == p.name)
                            {
                                return Err(Diagnostic::new(
                                    "XTSE0680",
                                    format!("unknown template parameter: {}", p.name),
                                    "compile",
                                ));
                            }
                        }
                    }
                    for p in params {
                        match &p.value {
                            BindingValue::Select(e) => {
                                validate_expression(e, &scope, templates.functions)?
                            }
                            BindingValue::Body(body)
                            | BindingValue::Document(body)
                            | BindingValue::Raw(body) => {
                                instructions(body, scope.clone(), templates)?
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
    let globals: Scope = sheet
        .globals
        .iter()
        .map(|b| b.name.clone())
        .chain(sheet.abstract_globals.iter().cloned())
        .collect();
    for (name, set) in &sheet.attribute_sets {
        let mut pending: Vec<&String> = set.uses.iter().collect();
        let mut seen = BTreeSet::new();
        while let Some(used) = pending.pop() {
            let Some(inner) = sheet.attribute_sets.get(used) else {
                return Err(Diagnostic::new(
                    "XTSE0710",
                    format!("unknown attribute set: {used}"),
                    "compile",
                ));
            };
            if used == name {
                return Err(Diagnostic::new(
                    "XTSE0720",
                    format!("attribute set uses itself: {name}"),
                    "compile",
                ));
            }
            if seen.insert(used) {
                pending.extend(&inner.uses);
            }
        }
    }
    let templates = TemplateNames {
        attribute_sets: sheet.attribute_sets.keys().cloned().collect(),
        character_maps: sheet.character_maps.keys().cloned().collect(),
        named: sheet
            .templates
            .iter()
            .filter_map(|t| t.name.clone().map(|n| (n, t)))
            .collect(),
        backwards: sheet.backwards,
        functions: &sheet.functions,
    };
    for set in sheet.attribute_sets.values() {
        instructions(&set.body, globals.clone(), &templates)?;
    }
    for b in &sheet.globals {
        match &b.value {
            BindingValue::Select(e) => validate_expression(e, &globals, templates.functions)?,
            BindingValue::Body(body) | BindingValue::Document(body) | BindingValue::Raw(body) => {
                instructions(body, globals.clone(), &templates)?
            }
        }
    }
    for accumulator in sheet.accumulators.values() {
        validate_expression(&accumulator.initial, &globals, templates.functions)?;
        let mut scope = globals.clone();
        scope.insert("value".into());
        for rule in &accumulator.rules {
            for branch in &rule.branches {
                for predicate in crate::pattern::expressions(branch) {
                    validate_expression(predicate, &globals, templates.functions)?;
                }
            }
            validate_expression(&rule.select, &scope, templates.functions)?;
        }
    }
    for definitions in sheet.keys.values() {
        for definition in definitions {
            for branch in &definition.branches {
                for predicate in crate::pattern::expressions(branch) {
                    validate_expression(predicate, &globals, templates.functions)?;
                }
            }
            validate_expression(&definition.value, &globals, templates.functions)?;
        }
    }
    for function in sheet.functions.values() {
        let mut scope = globals.clone();
        scope.extend(function.params.iter().map(|(p, _)| p.clone()));
        match &function.body {
            xpath::UserFunctionBody::Expression(body) => {
                validate_expression(body, &scope, templates.functions)?
            }
            xpath::UserFunctionBody::Constructor(body) => instructions(body, scope, &templates)?,
        }
    }
    for t in &sheet.templates {
        if let Some(branches) = &t.pattern {
            for b in branches {
                for expression_in_pattern in crate::pattern::expressions(b) {
                    validate_expression(expression_in_pattern, &globals, templates.functions)?;
                }
            }
        }
        let mut scope = globals.clone();
        for p in &t.params {
            match &p.value {
                BindingValue::Select(e) => validate_expression(e, &scope, templates.functions)?,
                BindingValue::Body(body)
                | BindingValue::Document(body)
                | BindingValue::Raw(body) => instructions(body, scope.clone(), &templates)?,
            }
            scope.insert(p.name.clone());
        }
        instructions(&t.body, scope, &templates)?;
    }
    Ok(())
}
