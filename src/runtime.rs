use crate::{
    Diagnostic, Stylesheet, TransformOptions,
    compile::{Binding, BindingValue, ComputedName, Content, Grouping, Instruction, Template},
    result::{self, Output},
    xpath::{self, Budget, Focus, Item, Value, Variables, XNode},
};
use std::rc::Rc;
thread_local! {
    static TRY_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
/// Split an error code into its namespace and local part.
fn error_name(code: &str) -> (String, String) {
    match code
        .strip_prefix("Q{")
        .and_then(|rest| rest.split_once('}'))
    {
        Some((uri, local)) => (uri.to_owned(), local.to_owned()),
        None => (crate::compile::ERROR_NAMESPACE.to_owned(), code.to_owned()),
    }
}
fn catch_matches(catch: &crate::compile::Catch, error: &Diagnostic) -> bool {
    let (uri, local) = error_name(&error.code);
    catch.errors.iter().any(|(test_uri, test_local)| {
        test_uri.as_ref().is_none_or(|u| *u == uri)
            && test_local.as_ref().is_none_or(|l| *l == local)
    })
}
fn limit() -> Diagnostic {
    Diagnostic::new("XPDY0130", "execution depth limit exceeded", "run")
}
#[derive(Clone, Copy, PartialEq)]
struct Rule {
    precedence: u32,
    template: usize,
    branch: usize,
    priority: f64,
}
impl Rule {
    fn compare(self, other: Self) -> std::cmp::Ordering {
        self.precedence.cmp(&other.precedence).then(
            self.priority
                .partial_cmp(&other.priority)
                .expect("finite or infinite template priorities")
                .then((self.template, self.branch).cmp(&(other.template, other.branch))),
        )
    }
    /// Ordering on (import precedence, priority) alone.
    fn rank(self, other: Self) -> std::cmp::Ordering {
        self.precedence.cmp(&other.precedence).then(
            self.priority
                .partial_cmp(&other.priority)
                .expect("comparable priorities"),
        )
    }
}
#[derive(Clone)]
struct Frame<'a> {
    focus: Focus<'a>,
    env: Rc<Variables<'a>>,
    depth: usize,
    mode: String,
    tunnel: Rc<Variables<'a>>,
    rule: Option<Rule>,
}
#[derive(Clone, Default)]
struct Supplied<'a> {
    ordinary: Variables<'a>,
    tunnel: Rc<Variables<'a>>,
}
impl<'a> Supplied<'a> {
    fn inherited(tunnel: Rc<Variables<'a>>) -> Self {
        Self {
            ordinary: Variables::new(),
            tunnel,
        }
    }
    fn insert(&mut self, binding: &Binding, value: Value<'a>) {
        if binding.tunnel {
            Rc::make_mut(&mut self.tunnel).insert(binding.name.clone(), value);
        } else {
            self.ordinary.insert(binding.name.clone(), value);
        }
    }
}
enum Task<'a> {
    /// Set the captured substrings that templates applied from xsl:analyze-string bodies see.
    SetAnalyzeGroups(Option<Vec<String>>),
    Apply(Focus<'a>, usize, String, Rc<Supplied<'a>>, Option<Rule>),
    ApplyArguments(
        Vec<Focus<'a>>,
        String,
        &'a [Binding],
        usize,
        Supplied<'a>,
        Frame<'a>,
        Option<Rule>,
    ),
    Body(&'a [Instruction], usize, Frame<'a>),
    Enter(
        &'a Template,
        Focus<'a>,
        Supplied<'a>,
        usize,
        String,
        Option<Rule>,
    ),
    RawCopy(Item<'a>, usize, bool),
    DeepCopy(XNode<'a>, usize, bool),
    FinishDocument(Output, usize),
    FinishTemplate(&'a crate::seqtype::SequenceType, Output, usize, bool, bool),
    FinishRawTemplate(&'a crate::seqtype::SequenceType, Output, usize),
    FinishRawNode(Output, usize, bool),
    FinishRawText(Output, usize),
    FinishRawAttribute(Output, usize),
    /// A standalone namespace node: the saved output, the depth and the prefix to extract.
    FinishRawNamespace(Output, usize, String),
    Value(Item<'a>, usize, bool),
    Close,
    FinishCapture(Capture, Output),
    RestoreRaw(bool),
    /// Restore the previous unescaped-text mode of the output.
    Escaping(bool),
    Parameters(&'a Template, usize, Variables<'a>, Frame<'a>),
    Arguments(&'a Template, &'a [Binding], usize, Supplied<'a>, Frame<'a>),
    EvaluateBinding(&'a Binding, Frame<'a>, BindNext<'a>),
    FinishBinding(&'a Binding, Frame<'a>, BindNext<'a>, Output, bool),
    FinishRawBinding(&'a Binding, Frame<'a>, BindNext<'a>, Output),
    Iterate(
        &'a Instruction,
        Rc<Value<'a>>,
        usize,
        Variables<'a>,
        Frame<'a>,
    ),
    IterateNext(
        &'a Instruction,
        Rc<Value<'a>>,
        usize,
        Variables<'a>,
        Frame<'a>,
    ),
}
/// The tail position of an `xsl:iterate` body reports back through this record.
struct IterationState<'a> {
    parameters: &'a [Binding],
    next: Option<Variables<'a>>,
    broken: bool,
}
enum BindNext<'a> {
    Local(&'a [Instruction], usize),
    Parameter(&'a Template, usize, Variables<'a>),
    Argument(&'a Template, &'a [Binding], usize, Supplied<'a>),
    ApplyArgument(
        Vec<Focus<'a>>,
        String,
        &'a [Binding],
        usize,
        Supplied<'a>,
        Option<Rule>,
    ),
}
impl BindNext<'_> {
    fn type_error(&self) -> &'static str {
        match self {
            Self::Parameter(..) => "XTTE0600",
            Self::Argument(..) | Self::ApplyArgument(..) => "XTTE0590",
            Self::Local(..) => "XTTE0570",
        }
    }
    fn binding_type_error(&self, binding: &Binding) -> &'static str {
        if binding.parameter && matches!(self, Self::Local(..)) {
            "XTTE0590"
        } else {
            self.type_error()
        }
    }
}
fn complete_binding<'a>(
    binding: &Binding,
    mut value: Value<'a>,
    mut frame: Frame<'a>,
    next: BindNext<'a>,
    tasks: &mut Vec<Task<'a>>,
) -> Result<(), Diagnostic> {
    if let Some(ty) = &binding.ty {
        value = ty.convert(value, next.binding_type_error(binding))?;
    }
    match next {
        BindNext::Local(body, index) => {
            Rc::make_mut(&mut frame.env).insert(binding.name.clone(), value);
            tasks.push(Task::Body(body, index, frame));
        }
        BindNext::Parameter(t, index, supplied) => {
            Rc::make_mut(&mut frame.env).insert(binding.name.clone(), value);
            tasks.push(Task::Parameters(t, index, supplied, frame));
        }
        BindNext::ApplyArgument(foci, mode, params, index, mut args, before) => {
            args.insert(binding, value);
            tasks.push(Task::ApplyArguments(
                foci, mode, params, index, args, frame, before,
            ));
        }
        BindNext::Argument(t, params, index, mut args) => {
            args.insert(binding, value);
            tasks.push(Task::Arguments(t, params, index, args, frame));
        }
    }
    Ok(())
}
fn emit_value<'a>(value: Value<'a>, tasks: &mut Vec<Task<'a>>, depth: usize, namespaces: bool) {
    for item in value.into_iter().rev() {
        tasks.push(Task::Value(item, depth, namespaces));
    }
}
struct RawCapture<'a> {
    items: Value<'a>,
    active: bool,
    conditional: Vec<ConditionalMarker<'a>>,
}
struct ConditionalMarker<'a> {
    position: usize,
    body: &'a [Instruction],
    frame: Frame<'a>,
    on_empty: bool,
}
fn raw_active(captures: &[RawCapture<'_>]) -> bool {
    captures.last().is_some_and(|c| c.active)
}
fn deemed_empty(item: &Item<'_>) -> bool {
    match item {
        Item::Absent => true,
        Item::Node(node) if node.is_document() || node.is_element() => {
            node.children().next().is_none()
        }
        Item::Node(node) => node.string().is_empty(),
        Item::Map(map) => map.len() == 0,
        Item::Array(members) => members.iter().flatten().all(deemed_empty),
        Item::Function(_) => false,
        item => item.string().is_empty(),
    }
}
fn vacuous(item: &Item<'_>) -> bool {
    match item {
        Item::Absent => true,
        Item::Node(node) if node.is_document() => node.children().next().is_none(),
        Item::Node(node) if node.is_text() => node.string().is_empty(),
        Item::Node(_) | Item::Map(_) | Item::Function(_) => false,
        Item::Array(members) => members.iter().flatten().all(vacuous),
        item => item.string().is_empty(),
    }
}
fn suspend_raw(captures: &mut [RawCapture<'_>]) -> bool {
    let active = raw_active(captures);
    if let Some(capture) = captures.last_mut() {
        capture.active = false;
    }
    active
}
fn restore_raw(captures: &mut [RawCapture<'_>], active: bool) {
    if let Some(capture) = captures.last_mut() {
        capture.active = active;
    }
}
fn begin_raw_node<'a>(
    output: &mut Output,
    captures: &mut [RawCapture<'a>],
    tasks: &mut Vec<Task<'a>>,
    depth: usize,
    document: bool,
) {
    let saved = std::mem::replace(output, Output::document(output.max));
    suspend_raw(captures);
    tasks.push(Task::FinishRawNode(saved, depth, document));
}
fn begin_raw_attribute<'a>(
    output: &mut Output,
    captures: &mut [RawCapture<'a>],
    tasks: &mut Vec<Task<'a>>,
    depth: usize,
) -> Result<(), Diagnostic> {
    let saved = std::mem::replace(output, Output::document(output.max));
    suspend_raw(captures);
    tasks.push(Task::FinishRawAttribute(saved, depth));
    output.start(result::Element {
        name: result::Name {
            qname: "_attribute".into(),
            local: "_attribute".into(),
            uri: None,
        },
        namespaces: Default::default(),
        attributes: vec![],
        inherit_namespaces: true,
    })
}
fn begin_raw_namespace<'a>(
    output: &mut Output,
    captures: &mut [RawCapture<'a>],
    tasks: &mut Vec<Task<'a>>,
    depth: usize,
    prefix: &str,
) -> Result<(), Diagnostic> {
    let saved = std::mem::replace(output, Output::document(output.max));
    suspend_raw(captures);
    tasks.push(Task::FinishRawNamespace(saved, depth, prefix.to_owned()));
    output.start(result::Element {
        name: result::Name {
            qname: "_namespace".into(),
            local: "_namespace".into(),
            uri: None,
        },
        namespaces: Default::default(),
        attributes: vec![],
        inherit_namespaces: true,
    })
}
fn raw_text<'a>(
    text: &str,
    trees: &crate::trees::Trees<'a>,
    max: usize,
) -> Result<Value<'a>, Diagnostic> {
    let mut output = Output::document(max);
    output.text(if text.is_empty() { " " } else { text })?;
    let value = trees.construct(
        output.value,
        Some(&crate::seqtype::SequenceType {
            kind: crate::seqtype::Kind::Item,
            min: 0,
            max: usize::MAX,
        }),
        "XTTE0570",
    )?;
    Ok(value
        .into_iter()
        .map(|item| match item {
            Item::Node(node) if text.is_empty() => Item::Node(node.empty_text()),
            other => other,
        })
        .collect())
}
pub(crate) fn nested_instruction_runs() -> usize {
    TRY_DEPTH.with(|depth| depth.get())
}

pub(crate) type DescendantGroups<'a> = Rc<Vec<Vec<XNode<'a>>>>;
type DescendantGroupIndex<'a> =
    std::collections::HashMap<(XNode<'a>, xpath::Name), DescendantGroups<'a>>;

pub(crate) struct FunctionRuntime<'a> {
    pub sheet: &'a Stylesheet,
    pub options: TransformOptions,
    pub trees: crate::trees::Trees<'a>,
    pub initial_root: Option<(usize, u32)>,
    pub initial_accumulators: Option<crate::mode::AccumulatorUse>,
    pub documents: std::cell::RefCell<std::collections::BTreeMap<String, Value<'a>>>,
    pub pattern_selections: std::cell::RefCell<
        std::collections::HashMap<
            crate::pattern::SelectionKey<'a>,
            std::collections::HashSet<XNode<'a>>,
        >,
    >,
    pub pattern_cache_bytes: std::cell::Cell<usize>,
    template_modes: std::cell::RefCell<std::collections::HashMap<String, Rc<Vec<usize>>>>,
    pub descendant_groups: std::cell::RefCell<DescendantGroupIndex<'a>>,
}

impl FunctionRuntime<'_> {
    fn templates_for_mode(
        &self,
        mode: &str,
        budget: &mut Budget,
    ) -> Result<Rc<Vec<usize>>, Diagnostic> {
        if let Some(templates) = self.template_modes.borrow().get(mode) {
            budget.tick()?;
            return Ok(templates.clone());
        }
        budget.charge(self.sheet.templates.len())?;
        let templates: Vec<_> = self
            .sheet
            .templates
            .iter()
            .enumerate()
            .filter_map(|(index, template)| {
                (template.pattern.is_some()
                    && template.modes.iter().any(|m| m == mode || m == "#all"))
                .then_some(index)
            })
            .collect();
        let bytes = templates
            .capacity()
            .saturating_mul(std::mem::size_of::<usize>())
            .saturating_add(mode.len())
            .saturating_add(128);
        let templates = Rc::new(templates);
        let used = self.pattern_cache_bytes.get();
        if bytes <= self.options.limits.max_temporary_bytes.saturating_sub(used) {
            self.template_modes
                .borrow_mut()
                .insert(mode.to_owned(), templates.clone());
            self.pattern_cache_bytes.set(used + bytes);
        }
        Ok(templates)
    }
}

struct Run<'a, 'r> {
    sheet: &'a Stylesheet,
    options: &'r TransformOptions,
    trees: &'r crate::trees::Trees<'a>,
    globals: Rc<Variables<'a>>,
}
enum Capture {
    Namespace(String),
    Attribute(result::Name),
    Comment,
    Text,
    /// `terminate`, and the evaluated `error-code` of a terminating message.
    Message(bool, Option<String>),
    Assertion,
    Pi(String),
}
fn parts<'a>(
    parts: &[xpath::Expr],
    focus: &Focus<'a>,
    env: &Variables<'a>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<String, Diagnostic> {
    let mut text = String::new();
    for e in parts {
        let mut v = xpath::eval(e, focus, env, budget, 0, backwards)?;
        if backwards {
            v.truncate(1);
        }
        text.push_str(&xpath::simple_string(&v, " ", usize::MAX, backwards)?);
    }
    Ok(text)
}
fn ncname(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}
fn computed_name(
    n: &ComputedName,
    attribute: bool,
    frame: &Frame<'_>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<result::Name, Diagnostic> {
    let text = parts(&n.parts, &frame.focus, &frame.env, budget, backwards)?;
    let text = text.trim();
    let fields: Vec<_> = text.split(':').collect();
    let code = if attribute { "XTDE0850" } else { "XTDE0820" };
    if fields.len() > 2 || fields.iter().any(|s| !ncname(s)) {
        return Err(Diagnostic::new(
            code,
            "computed name is not a supported lexical QName",
            "run",
        ));
    }
    let (mut prefix, local) = if fields.len() == 2 {
        (fields[0].to_owned(), fields[1])
    } else {
        (String::new(), fields[0])
    };
    let uri = if let Some(es) = &n.namespace {
        parts(es, &frame.focus, &frame.env, budget, backwards)?
    } else if !prefix.is_empty() {
        n.bindings.get(&prefix).cloned().ok_or_else(|| {
            Diagnostic::new(
                if attribute { "XTDE0860" } else { "XTDE0830" },
                "unbound computed-name prefix",
                "run",
            )
        })?
    } else if attribute {
        String::new()
    } else {
        n.bindings.get("").cloned().unwrap_or_default()
    };
    if uri == "http://www.w3.org/2000/xmlns/"
        || prefix == "xml" && uri != "http://www.w3.org/XML/1998/namespace"
    {
        return Err(Diagnostic::new(
            if attribute { "XTDE0865" } else { "XTDE0835" },
            "reserved computed namespace",
            "run",
        ));
    }
    if attribute && text == "xmlns" && n.namespace.is_none() {
        return Err(Diagnostic::new(
            "XTDE0855",
            "cannot create an xmlns attribute",
            "run",
        ));
    }
    if prefix == "xmlns" {
        prefix = "ns".into();
    }
    if uri.is_empty() {
        prefix.clear();
    }
    if uri == "http://www.w3.org/XML/1998/namespace" {
        prefix = "xml".into();
    }
    Ok(result::Name {
        qname: if prefix.is_empty() {
            local.into()
        } else {
            format!("{prefix}:{local}")
        },
        local: local.into(),
        uri: if uri.is_empty() { None } else { Some(uri) },
    })
}
fn finish_capture(
    kind: Capture,
    value: String,
    output: &mut Output,
    budget: &mut Budget,
) -> Result<(), Diagnostic> {
    match kind {
        Capture::Attribute(name) => output.attribute(name, value),
        Capture::Namespace(prefix) => {
            const XML: &str = "http://www.w3.org/XML/1998/namespace";
            if value.is_empty() {
                return Err(Diagnostic::new(
                    "XTDE0930",
                    "xsl:namespace produced a zero-length string",
                    "run",
                ));
            }
            if value == "http://www.w3.org/2000/xmlns/" {
                return Err(Diagnostic::new(
                    "XTDE0905",
                    "a namespace node cannot have the xmlns namespace as its value",
                    "run",
                ));
            }
            // The xml prefix and the XML namespace go together, and nothing else may pair up.
            if (prefix == "xml") != (value == XML) {
                return Err(Diagnostic::new(
                    "XTDE0925",
                    "the xml prefix and the XML namespace must be bound to each other",
                    "run",
                ));
            }
            output.namespace(&prefix, &value)
        }
        Capture::Text => output.text(&value),
        Capture::Comment => {
            let mut value = value.replace("--", "- -");
            while value.contains("--") {
                value = value.replace("--", "- -");
            }
            if value.ends_with('-') {
                value.push(' ');
            }
            output.comment(&value)
        }
        Capture::Assertion => Err(Diagnostic::new("XTMM9001", value, "run")),
        Capture::Message(terminate, code) => {
            if terminate {
                Err(Diagnostic::new(
                    code.as_deref().unwrap_or("XTMM9000"),
                    value,
                    "run",
                ))
            } else {
                budget.messages.push(value);
                Ok(())
            }
        }
        Capture::Pi(name) => output.pi(&name, &value.replace("?>", "? >")),
    }
}
fn capture<'a>(
    content: &'a Content,
    kind: Capture,
    frame: Frame<'a>,
    sheet: &Stylesheet,
    budget: &mut Budget,
    output: &mut Output,
    tasks: &mut Vec<Task<'a>>,
) -> Result<(), Diagnostic> {
    match content {
        Content::Select(e, sep) => {
            let v = xpath::eval(e, &frame.focus, &frame.env, budget, 0, sheet.backwards)?;
            let sep = parts(sep, &frame.focus, &frame.env, budget, sheet.backwards)?;
            finish_capture(
                kind,
                xpath::simple_string(
                    &v,
                    &sep,
                    output.max.saturating_sub(output.value.len()),
                    sheet.backwards,
                )?,
                output,
                budget,
            )
        }
        Content::Body(body, sep) => {
            let separator = parts(sep, &frame.focus, &frame.env, budget, sheet.backwards)?;
            let captured = Output::simple(output.max.saturating_sub(output.value.len()), separator);
            let saved = std::mem::replace(output, captured);
            tasks.push(Task::FinishCapture(kind, saved));
            tasks.push(Task::Body(body, 0, frame));
            Ok(())
        }
    }
}
type Group<'a> = (Option<Value<'a>>, Value<'a>);
fn form_groups<'a>(
    items: Value<'a>,
    grouping: &Grouping,
    env: &Variables<'a>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<Vec<Group<'a>>, Diagnostic> {
    let size = items.len();
    let at = |index: usize, item: &Item<'a>| Focus {
        item: item.clone(),
        position: index + 1,
        size,
    };
    let mut groups: Vec<Group<'a>> = vec![];
    match grouping {
        Grouping::By(e, composite, collation) => {
            for (index, item) in items.iter().enumerate() {
                budget.tick()?;
                let keys = xpath::flatten_arrays(xpath::eval(
                    e,
                    &at(index, item),
                    env,
                    budget,
                    0,
                    backwards,
                )?)?;
                if *composite {
                    let keys: Vec<_> = keys
                        .iter()
                        .map(|item| match xpath::atomize(item) {
                            Item::Untyped(value) => Item::String(value),
                            item => item,
                        })
                        .collect();
                    match groups.iter_mut().find(|(key, _)| {
                        key.as_ref().is_some_and(|key| {
                            key.len() == keys.len()
                                && key.iter().zip(&keys).all(|(left, right)| {
                                    crate::deep_equal::atomic_equal_with(
                                        left, right, true, *collation,
                                    )
                                })
                        })
                    }) {
                        Some((_, members)) => members.push(item.clone()),
                        None => groups.push((Some(keys), vec![item.clone()])),
                    }
                    continue;
                }
                let mut seen: Vec<Item<'a>> = vec![];
                for key in keys.iter().map(|item| match xpath::atomize(item) {
                    Item::Untyped(value) => Item::String(value),
                    item => item,
                }) {
                    if seen
                        .iter()
                        .any(|k| crate::deep_equal::atomic_equal_with(k, &key, true, *collation))
                    {
                        continue;
                    }
                    match groups.iter_mut().find(|(k, _)| {
                        k.as_ref().is_some_and(|k| {
                            crate::deep_equal::atomic_equal_with(&k[0], &key, true, *collation)
                        })
                    }) {
                        Some((_, members)) => members.push(item.clone()),
                        None => groups.push((Some(vec![key.clone()]), vec![item.clone()])),
                    }
                    seen.push(key);
                }
            }
        }
        Grouping::Adjacent(e, composite, collation) => {
            for (index, item) in items.iter().enumerate() {
                budget.tick()?;
                let keys = xpath::flatten_arrays(xpath::eval(
                    e,
                    &at(index, item),
                    env,
                    budget,
                    0,
                    backwards,
                )?)?;
                if !*composite && keys.len() != 1 {
                    return Err(Diagnostic::new(
                        "XTTE1100",
                        "group-adjacent requires a single grouping key per item",
                        "run",
                    ));
                }
                let keys: Vec<_> = keys
                    .iter()
                    .map(|item| match xpath::atomize(item) {
                        Item::Untyped(value) => Item::String(value),
                        item => item,
                    })
                    .collect();
                match groups.last_mut() {
                    Some((Some(k), members))
                        if k.len() == keys.len()
                            && k.iter().zip(&keys).all(|(left, right)| {
                                crate::deep_equal::atomic_equal_with(left, right, true, *collation)
                            }) =>
                    {
                        members.push(item.clone());
                    }
                    _ => groups.push((Some(keys), vec![item.clone()])),
                }
            }
        }
        Grouping::Starting(branches) | Grouping::Ending(branches) => {
            let ending = matches!(grouping, Grouping::Ending(_));
            let mut after_end = true;
            for item in &items {
                budget.tick()?;
                let mut hit = false;
                for branch in branches {
                    if crate::pattern::matches_item(branch, item, env, budget, backwards)? {
                        hit = true;
                        break;
                    }
                }
                if ending {
                    match groups.last_mut() {
                        Some((_, members)) if !after_end => members.push(item.clone()),
                        _ => groups.push((None, vec![item.clone()])),
                    }
                    after_end = hit;
                } else {
                    match groups.last_mut() {
                        Some((_, members)) if !hit => members.push(item.clone()),
                        _ => groups.push((None, vec![item.clone()])),
                    }
                }
            }
        }
    }
    Ok(groups)
}
fn number_matches<'a>(
    patterns: &[crate::pattern::Branch],
    node: XNode<'a>,
    env: &Variables<'a>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<bool, Diagnostic> {
    for branch in patterns {
        if crate::pattern::matches(branch, node, env, budget, backwards)? {
            return Ok(true);
        }
    }
    Ok(false)
}
/// The sequence of numbers `xsl:number` computes for its position in the tree.
fn number_text<'a>(
    spec: &crate::compile::NumberSpec,
    focus: &Focus<'a>,
    env: &Variables<'a>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<String, Diagnostic> {
    use crate::compile::NumberLevel;
    let numbers: Vec<num_bigint::BigInt> = if let Some(value) = &spec.value {
        let items = xpath::eval(value, focus, env, budget, 0, backwards)?;
        let mut out = vec![];
        for item in &items {
            let invalid = || {
                Diagnostic::new(
                    "XTDE0980",
                    "xsl:number value must be a non-negative number",
                    "run",
                )
            };
            let number = match xpath::atomize(item) {
                Item::Number(number) => number,
                Item::Untyped(value)
                | Item::String(value)
                | Item::DerivedString(_, value)
                | Item::AnyUri(value) => {
                    crate::number::Number::cast("double", value.trim()).map_err(|_| invalid())?
                }
                Item::Boolean(value) => {
                    crate::number::Number::Integer(num_bigint::BigInt::from(u8::from(value)))
                }
                _ => return Err(invalid()),
            };
            let rounded = number
                .round(&num_bigint::BigInt::from(0), false)
                .and_then(|value| value.convert("integer"))
                .map_err(|_| invalid())?;
            let crate::number::Number::Integer(value) = rounded else {
                unreachable!()
            };
            if value < num_bigint::BigInt::from(0) {
                return Err(invalid());
            }
            out.push(value);
        }
        out
    } else {
        let node = match &spec.select {
            Some(select) => match xpath::eval(select, focus, env, budget, 0, backwards)?.as_slice()
            {
                [Item::Node(n)] => *n,
                _ => {
                    return Err(Diagnostic::new(
                        "XTTE1000",
                        "xsl:number select must be a single node",
                        "run",
                    ));
                }
            },
            None => match focus.item {
                Item::Node(n) => n,
                _ => {
                    return Err(Diagnostic::new(
                        "XTTE0990",
                        "xsl:number requires a context node",
                        "run",
                    ));
                }
            },
        };
        let (kind_name, kind) = (
            node.name(),
            (
                node.is_element(),
                node.is_attribute(),
                node.is_text(),
                node.is_comment(),
                node.is_pi(),
            ),
        );
        let mut counted = |candidate: XNode<'a>, budget: &mut Budget| -> Result<bool, Diagnostic> {
            match &spec.count {
                Some(patterns) => number_matches(patterns, candidate, env, budget, backwards),
                None => Ok((
                    candidate.is_element(),
                    candidate.is_attribute(),
                    candidate.is_text(),
                    candidate.is_comment(),
                    candidate.is_pi(),
                ) == kind
                    && (candidate.is_text()
                        || candidate.is_comment()
                        || candidate.name() == kind_name)),
            }
        };
        let is_from = |candidate: XNode<'a>, budget: &mut Budget| -> Result<bool, Diagnostic> {
            match &spec.from {
                Some(patterns) => number_matches(patterns, candidate, env, budget, backwards),
                None => Ok(false),
            }
        };
        let position_among_siblings =
            |target: XNode<'a>,
             counted: &mut dyn FnMut(XNode<'a>, &mut Budget) -> Result<bool, Diagnostic>,
             budget: &mut Budget|
             -> Result<u64, Diagnostic> {
                let mut position = 1;
                if let Some(parent) = target.parent() {
                    if target.is_attribute() {
                        return Ok(1);
                    }
                    for sibling in parent.children() {
                        budget.tick()?;
                        if sibling == target {
                            break;
                        }
                        if counted(sibling, budget)? {
                            position += 1;
                        }
                    }
                }
                Ok(position)
            };
        let counted_numbers = match spec.level {
            NumberLevel::Single => {
                let mut current = Some(node);
                let mut target = None;
                while let Some(candidate) = current {
                    budget.tick()?;
                    if counted(candidate, budget)? {
                        target = Some(candidate);
                        break;
                    }
                    if is_from(candidate, budget)? {
                        break;
                    }
                    current = candidate.parent();
                }
                match target {
                    Some(target) => vec![position_among_siblings(target, &mut counted, budget)?],
                    None => vec![],
                }
            }
            NumberLevel::Multiple => {
                let mut chain = vec![];
                let mut current = Some(node);
                while let Some(candidate) = current {
                    budget.tick()?;
                    if counted(candidate, budget)? {
                        chain.push(candidate);
                    }
                    if is_from(candidate, budget)? {
                        break;
                    }
                    current = candidate.parent();
                }
                chain.reverse();
                let mut out = vec![];
                for target in chain {
                    out.push(position_among_siblings(target, &mut counted, budget)?);
                }
                out
            }
            NumberLevel::Any => {
                let mut total = 0u64;
                let mut seen_self = false;
                let root = node.root();
                let everything = root.descendants();
                for candidate in everything {
                    budget.tick()?;
                    if is_from(candidate, budget)? {
                        total = 0;
                    }
                    if counted(candidate, budget)? {
                        total += 1;
                    }
                    if candidate == node
                        || (node.is_attribute() && node.parent() == Some(candidate))
                    {
                        seen_self = true;
                        break;
                    }
                }
                if seen_self && node.is_attribute() && node.parent().is_some() {
                    if is_from(node, budget)? {
                        total = 0;
                    }
                    if counted(node, budget)? {
                        total += 1;
                    }
                }
                if seen_self && total > 0 {
                    vec![total]
                } else {
                    vec![]
                }
            }
        };
        counted_numbers
            .into_iter()
            .map(num_bigint::BigInt::from)
            .collect()
    };
    let offsets =
        if let Some(value) = &spec.start_at {
            let value = parts(value, focus, env, budget, backwards)?;
            Some(crate::numbering::parse_start_at(&value).map_err(|_| {
                Diagnostic::new("XTDE0030", "invalid xsl:number start-at list", "run")
            })?)
        } else {
            None
        };
    let numbers: Vec<num_bigint::BigInt> = numbers
        .into_iter()
        .enumerate()
        .map(|(index, value)| match &offsets {
            Some(offsets) => value + &offsets[index.min(offsets.len() - 1)] - 1,
            None => value,
        })
        .collect();
    let mut text = |parts: &[xpath::Expr]| parts_text(parts, focus, env, budget, backwards);
    if let Some(value) = &spec.lang {
        let value = text(value)?;
        crate::string_type::StringType::Language
            .cast(&value)
            .map_err(|_| Diagnostic::new("XTDE0030", "invalid xsl:number language", "run"))?;
    }
    if let Some(value) = &spec.letter_value {
        let value = text(value)?;
        if !matches!(value.as_str(), "alphabetic" | "traditional") {
            return Err(Diagnostic::new(
                "XTDE0030",
                "invalid xsl:number letter-value",
                "run",
            ));
        }
    }
    let format = text(&spec.format)?;
    let ordinal = !text(&spec.ordinal)?.is_empty();
    let separator = text(&spec.grouping_separator)?;
    let size = text(&spec.grouping_size)?;
    let grouping =
        (!separator.is_empty() && !size.is_empty()).then(|| crate::numbering::Grouping {
            separator,
            size: size.trim().parse().unwrap_or(0),
        });
    Ok(crate::numbering::format_list(
        &numbers,
        &format,
        ordinal,
        grouping.as_ref(),
    ))
}
fn parts_text<'a>(
    parts_list: &[xpath::Expr],
    focus: &Focus<'a>,
    env: &Variables<'a>,
    budget: &mut Budget,
    backwards: bool,
) -> Result<String, Diagnostic> {
    parts(parts_list, focus, env, budget, backwards)
}
fn focus_sequence(value: Value<'_>) -> Vec<Focus<'_>> {
    let size = value.len();
    value
        .into_iter()
        .enumerate()
        .map(|(i, item)| Focus {
            item,
            position: i + 1,
            size,
        })
        .collect()
}
/// Principal result, secondary documents (href, content) and message texts.
type AllResults = (String, Vec<(String, String)>, Vec<String>);
fn source_uri(options: &TransformOptions) -> Result<Option<&str>, Diagnostic> {
    let Some(uri) = options.source_uri.as_deref() else {
        return Ok(None);
    };
    if uri.contains('#') || crate::uri_resolution::resolve(uri, None).is_err() {
        return Err(Diagnostic::new(
            "RUST_XSLT_INVALID_URI",
            "source URI must be an absolute URI without a fragment",
            "run",
        ));
    }
    Ok(Some(uri))
}
/// Transform and also return the documents created by `xsl:result-document`.
pub(crate) fn transform_all(
    sheet: &Stylesheet,
    source: &str,
    options: &TransformOptions,
) -> Result<AllResults, Diagnostic> {
    let prepared = crate::whitespace::prepare(sheet, source, false)?;
    let source = prepared.as_deref().unwrap_or(source);
    let absent = source.is_empty()
        && (options.initial_template.is_some()
            || options.initial_match_selection.is_some()
            || options.initial_function.is_some());
    let doc = crate::parse(if absent { "<_absent/>" } else { source }, "parse")?;
    let root = Focus {
        item: if absent {
            Item::Absent
        } else {
            Item::Node(XNode::tree(doc.root()).with_document_uri(source_uri(options)?))
        },
        position: 1,
        size: 1,
    };
    let sources = typed_arena::Arena::new();
    let documents = typed_arena::Arena::new();
    let trees = crate::trees::Trees::new(&sources, &documents, options.limits.max_temporary_bytes);
    let mut budget = Budget::new(options.limits);
    let principal = execute(sheet, root, options, &mut budget, true, &trees)?;
    Ok((
        principal,
        std::mem::take(&mut budget.secondary),
        std::mem::take(&mut budget.messages),
    ))
}
pub(crate) fn transform(
    sheet: &Stylesheet,
    source: &str,
    options: &TransformOptions,
) -> Result<String, Diagnostic> {
    let prepared = crate::whitespace::prepare(sheet, source, false)?;
    let source = prepared.as_deref().unwrap_or(source);
    let absent = source.is_empty()
        && (options.initial_template.is_some()
            || options.initial_match_selection.is_some()
            || options.initial_function.is_some());
    let doc = crate::parse(if absent { "<_absent/>" } else { source }, "parse")?;
    let root = Focus {
        item: if absent {
            Item::Absent
        } else {
            Item::Node(XNode::tree(doc.root()).with_document_uri(source_uri(options)?))
        },
        position: 1,
        size: 1,
    };
    let sources = typed_arena::Arena::new();
    let documents = typed_arena::Arena::new();
    let trees = crate::trees::Trees::new(&sources, &documents, options.limits.max_temporary_bytes);
    execute(
        sheet,
        root,
        options,
        &mut Budget::new(options.limits),
        true,
        &trees,
    )
}
pub(crate) fn transform_record(
    sheet: &Stylesheet,
    source: &str,
    options: &TransformOptions,
    budget: &mut Budget,
    position: usize,
    inherited_preserve: bool,
) -> Result<String, Diagnostic> {
    budget.functions = sheet.functions.clone();
    budget.keys = sheet.keys.clone();
    budget.xpath_only = sheet.xpath_only;
    budget.decimal_formats = sheet.decimal_formats.clone();
    let prepared = crate::whitespace::prepare(sheet, source, inherited_preserve)?;
    let source = prepared.as_deref().unwrap_or(source);
    let doc = crate::parse(source, "parse")?;
    let root = Focus {
        item: Item::Node(XNode::tree(doc.root_element())),
        position,
        size: 1,
    };
    let sources = typed_arena::Arena::new();
    let documents = typed_arena::Arena::new();
    let trees = crate::trees::Trees::new(&sources, &documents, options.limits.max_temporary_bytes);
    execute(sheet, root, options, budget, false, &trees)
}
fn copied_leaf(node: XNode<'_>, output: &mut Output) -> Result<(), Diagnostic> {
    if let Some((name, uri)) = node.attribute {
        output.attribute(result::attribute_name(node.raw, name, uri), node.string())
    } else if let Some((prefix, uri)) = node.namespace {
        // A namespace node in element content declares its namespace; at document level it is
        // an error (XTDE0420).
        output.namespace(prefix, uri)
    } else if node.is_text() {
        output.text(&node.string())
    } else if node.is_comment() {
        output.comment(&node.string())
    } else if node.is_pi() {
        let pi = node.raw.pi().unwrap();
        output.pi(pi.target, pi.value.unwrap_or_default())
    } else {
        Ok(())
    }
}
pub(crate) fn parameter_value<'a>(value: &crate::ParameterValue) -> Result<Value<'a>, Diagnostic> {
    use crate::{ParameterValue as P, number::Number};
    Ok(match value {
        P::Empty => vec![],
        P::String(s) => vec![Item::String(s.clone())],
        P::UntypedAtomic(s) => vec![Item::Untyped(s.clone())],
        P::Boolean(v) => vec![Item::Boolean(*v)],
        P::Integer(s) => vec![Item::Number(Number::cast("integer", s)?)],
        P::Decimal(s) => vec![Item::Number(Number::cast("decimal", s)?)],
        P::Double(n) => vec![Item::Number(Number::Double(*n))],
        P::Float(n) => vec![Item::Number(Number::Float(*n))],
        P::Sequence(members) => {
            let mut items = vec![];
            for member in members {
                items.extend(parameter_value(member)?);
            }
            items
        }
    })
}
fn insert_parameter<'a>(
    parameters: &mut Variables<'a>,
    name: &str,
    value: Value<'a>,
) -> Result<(), Diagnostic> {
    let name = crate::qname::external(name)?;
    if parameters.insert(name.clone(), value).is_some() {
        return Err(Diagnostic::new(
            "RUST_XSLT_INVALID_PARAMETER",
            format!("duplicate external parameter: {name}"),
            "run",
        ));
    }
    Ok(())
}
fn execute<'a>(
    sheet: &'a Stylesheet,
    root: Focus<'a>,
    options: &TransformOptions,
    budget: &mut Budget,
    declaration: bool,
    trees: &crate::trees::Trees<'a>,
) -> Result<String, Diagnostic> {
    budget.functions = sheet.functions.clone();
    budget.keys = sheet.keys.clone();
    budget.xpath_only = sheet.xpath_only;
    budget.decimal_formats = sheet.decimal_formats.clone();
    budget.resolver = options.resolver.clone();
    // The global context item the stylesheet declared it expects, and what global variables see.
    let global_root = match (&sheet.global_context, &root.item) {
        (Some(declared), Item::Absent)
            if declared.usage == crate::compile::ContextUse::Required =>
        {
            return Err(Diagnostic::new(
                "XTDE3086",
                "the stylesheet requires a global context item and none was supplied",
                "run",
            ));
        }
        (Some(declared), _) if declared.usage == crate::compile::ContextUse::Absent => Focus {
            item: Item::Absent,
            position: 0,
            size: 0,
        },
        (Some(declared), item) if !matches!(item, Item::Absent) => {
            if let Some(ty) = &declared.ty
                && !ty.matches(std::slice::from_ref(item))
            {
                return Err(Diagnostic::new(
                    "XTTE0590",
                    "the global context item does not match its declared type",
                    "run",
                ));
            }
            root.clone()
        }
        _ => root.clone(),
    };
    let mut parameters = Variables::new();
    for (name, value) in &options.parameters {
        budget.tick()?;
        insert_parameter(&mut parameters, name, vec![Item::String(value.clone())])?;
    }
    for (name, value) in &options.typed_parameters {
        budget.tick()?;
        insert_parameter(&mut parameters, name, parameter_value(value)?)?;
    }
    let mut initial_parameters = Supplied::default();
    for (name, value) in &options.initial_parameters {
        budget.tick()?;
        insert_parameter(
            &mut initial_parameters.ordinary,
            name,
            parameter_value(value)?,
        )?;
    }
    for (name, value) in &options.initial_tunnel_parameters {
        budget.tick()?;
        insert_parameter(
            Rc::make_mut(&mut initial_parameters.tunnel),
            name,
            parameter_value(value)?,
        )?;
    }
    let limits = options.limits;
    let mut globals = Variables::new();
    globals.runtime = Some(Rc::new(FunctionRuntime {
        sheet,
        options: options.clone(),
        trees: trees.clone(),
        documents: std::cell::RefCell::new(std::collections::BTreeMap::new()),
        pattern_selections: std::cell::RefCell::new(std::collections::HashMap::new()),
        pattern_cache_bytes: std::cell::Cell::new(0),
        template_modes: std::cell::RefCell::new(std::collections::HashMap::new()),
        descendant_groups: std::cell::RefCell::new(std::collections::HashMap::new()),
        initial_root: if options.initial_template.is_none() {
            match root.item {
                Item::Node(node) => {
                    let order = node.root().order();
                    Some((order.0, order.1))
                }
                _ => None,
            }
        } else {
            None
        },
        initial_accumulators: if options.initial_template.is_none() {
            let mode = options
                .initial_mode
                .as_deref()
                .map(|name| {
                    if name == "#unnamed" {
                        Ok(String::new())
                    } else {
                        crate::qname::external(name)
                    }
                })
                .transpose()?
                .unwrap_or_else(|| sheet.default_mode.clone());
            sheet
                .modes
                .get(&mode)
                .and_then(|mode| mode.accumulators.clone())
        } else {
            None
        },
    }));
    if let Item::Node(node) = root.item
        && let Some(uri) = node.document_uri()
    {
        let key = xpath::document_key(uri);
        let document = vec![Item::Node(node)];
        globals.insert(format!("{}{key}", xpath::GLOBAL_PREFIX), document.clone());
        globals.insert(key, document);
    }
    // Documents named by literal URIs in the stylesheet are loaded up front.
    {
        for uri in &sheet.document_uris {
            budget.tick()?;
            if globals.contains_key(&xpath::document_key(uri)) {
                continue;
            }
            let text = sheet.stylesheet_sources.get(uri).cloned().or_else(|| {
                options
                    .resolver
                    .as_ref()
                    .and_then(|resolver| (resolver.0)(uri).ok())
            });
            let Some(text) = text else {
                continue;
            };
            let absolute_uri = crate::uri_resolution::resolve(uri, None)
                .ok()
                .map(|_| uri.as_str());
            let document = match trees.load_document(text, absolute_uri, sheet) {
                Ok(document) => document,
                Err(error) if error.code == "XPDY0130" => return Err(error),
                Err(_) => continue,
            };
            let key = xpath::document_key(uri);
            globals.insert(format!("{}{key}", xpath::GLOBAL_PREFIX), document.clone());
            globals.insert(key, document);
        }
    }
    xpath::clear_deferred_globals();
    let mut pending: Vec<_> = sheet.globals.iter().collect();
    while !pending.is_empty() {
        let before = pending.len();
        let mut remaining = vec![];
        for b in pending {
            budget.tick()?;
            if let Some(s) = parameters.get(&b.name).filter(|_| b.parameter) {
                let mut v = (*s).clone();
                if let Some(ty) = &b.ty {
                    v = ty.convert(v, "XTTE0590")?;
                }
                globals.insert(format!("{}{}", xpath::GLOBAL_PREFIX, b.name), v.clone());
                globals.insert(b.name.clone(), v);
                continue;
            }
            if b.required {
                return Err(Diagnostic::new(
                    "XTDE0050",
                    format!("required global parameter not supplied: {}", b.name),
                    "run",
                ));
            }
            if b.implicit_required {
                return Err(Diagnostic::new(
                    "XTDE0700",
                    format!(
                        "implicitly required global parameter not supplied: {}",
                        b.name
                    ),
                    "run",
                ));
            }
            let evaluated = match &b.value {
                BindingValue::Select(e) => {
                    xpath::eval(e, &global_root, &globals, budget, 0, sheet.backwards)
                }
                BindingValue::Body(body)
                | BindingValue::Document(body)
                | BindingValue::Raw(body) => {
                    let env = Rc::new(globals.clone());
                    let frame = Frame {
                        focus: global_root.clone(),
                        env: env.clone(),
                        depth: 0,
                        mode: String::new(),
                        tunnel: Rc::new(Variables::new()),
                        rule: None,
                    };
                    let run = Run {
                        sheet,
                        options,
                        trees,
                        globals: env,
                    };
                    if matches!(b.value, BindingValue::Raw(_)) {
                        let mut captured = vec![];
                        run_tasks(
                            &run,
                            budget,
                            vec![Task::Body(body, 0, frame)],
                            Output::document(limits.max_output_bytes),
                            Some(&mut captured),
                        )
                        .map(|_| captured)
                    } else {
                        run_tasks(
                            &run,
                            budget,
                            vec![Task::Body(body, 0, frame)],
                            Output::document(limits.max_output_bytes),
                            None,
                        )
                        .and_then(|xml| {
                            trees.set_next_base(b.base_uri.as_deref().map(str::to_owned));
                            trees.construct(
                                xml,
                                if matches!(b.value, BindingValue::Document(_)) {
                                    None
                                } else {
                                    b.ty.as_ref()
                                },
                                if b.parameter { "XTTE0600" } else { "XTTE0570" },
                            )
                        })
                    }
                }
            };
            match evaluated {
                Ok(mut v) => {
                    if let Some(ty) = &b.ty {
                        v = ty.convert(v, if b.parameter { "XTTE0600" } else { "XTTE0570" })?;
                    }
                    globals.insert(format!("{}{}", xpath::GLOBAL_PREFIX, b.name), v.clone());
                    globals.insert(b.name.clone(), v);
                }
                Err(e) if e.code == "XPST0008" => remaining.push(b),
                // Depends on an abstract component: an error only if something reads it.
                Err(e) if e.code == "XTDE3052" => xpath::defer_global(&b.name),
                Err(e) => return Err(e),
            }
        }
        if remaining.len() == before {
            return Err(Diagnostic::new(
                "XTDE0640",
                "circular global variable dependency",
                "run",
            ));
        }
        pending = remaining;
    }
    let globals = Rc::new(globals);
    let output = Output::new(limits.max_output_bytes, sheet.text_output)
        .with_serialization(sheet.markup, sheet.doctype.clone())
        .with_uri_escaping(sheet.escape_uri_attributes)
        .with_metadata(crate::result::Metadata {
            enabled: sheet.include_content_type,
            media: sheet
                .media_type
                .clone()
                .unwrap_or_else(|| "text/html".into()),
            encoding: sheet.encoding,
        })
        .with_cdata(sheet.cdata_elements.clone())
        .with_item_separator(sheet.item_separator.clone())
        .with_char_map(sheet.char_map.clone());
    let initial_mode = options
        .initial_mode
        .as_deref()
        .map(|name| {
            if name == "#unnamed" {
                Ok(String::new())
            } else {
                crate::qname::external(name)
            }
        })
        .transpose()?
        .unwrap_or_else(|| {
            if options.initial_template.is_some() {
                String::new()
            } else {
                sheet.default_mode.clone()
            }
        });
    if options.initial_template.is_none()
        && options.initial_mode.is_some()
        && !initial_mode.is_empty()
        && initial_mode != sheet.default_mode
    {
        let declared = sheet.modes.get(&initial_mode);
        let implicit = sheet
            .templates
            .iter()
            .any(|t| t.pattern.is_some() && t.modes.contains(&initial_mode));
        if declared.is_none() && !implicit
            || declared.is_some_and(|m| match m.visibility {
                Some(visibility) => visibility == crate::mode::Visibility::Private,
                // A mode of a package is private unless it says otherwise.
                None => sheet.package,
            })
        {
            return Err(Diagnostic::new(
                "XTDE0045",
                format!("ineligible initial mode: {initial_mode}"),
                "run",
            ));
        }
    }
    let tasks = if let Some(name) = &options.initial_template {
        let name = crate::qname::external(name)?;
        let t = sheet
            .templates
            .iter()
            .find(|t| t.name.as_ref() == Some(&name))
            .ok_or_else(|| {
                Diagnostic::new(
                    "XTDE0040",
                    format!("unknown initial template: {name}"),
                    "run",
                )
            })?;
        // In a package only public (or final) templates are entry points.
        if sheet.package && !matches!(t.visibility, "public" | "final") {
            return Err(Diagnostic::new(
                "XTDE0040",
                format!("the initial template {name} is not public"),
                "run",
            ));
        }
        vec![Task::Enter(
            t,
            root,
            initial_parameters,
            0,
            initial_mode,
            None,
        )]
    } else if let Some((name, arguments)) = &options.initial_function {
        let name = crate::qname::external(name)?;
        let public = budget
            .functions
            .get(&(name.clone(), arguments.len()))
            .is_some_and(|f| f.dynamic_visible && !f.is_abstract);
        if !public {
            return Err(Diagnostic::new(
                "XTDE0041",
                format!("no public function {name}#{}", arguments.len()),
                "run",
            ));
        }
        let arguments: Vec<String> = arguments.iter().map(|a| format!("({a})")).collect();
        let call = format!("{name}({})", arguments.join(","));
        let call = match &options.initial_function_check {
            Some(check) => format!("let $result := {call} return ({check})"),
            None => call,
        };
        let namespaces = [
            ("xs", "http://www.w3.org/2001/XMLSchema"),
            ("fn", "http://www.w3.org/2005/xpath-functions"),
            ("math", "http://www.w3.org/2005/xpath-functions/math"),
            ("map", "http://www.w3.org/2005/xpath-functions/map"),
            ("array", "http://www.w3.org/2005/xpath-functions/array"),
        ]
        .into_iter()
        .map(|(p, u)| (p.to_owned(), u.to_owned()))
        .collect();
        let expression = xpath::parse(&call, namespaces)?;
        let value = xpath::eval(&expression, &root, &globals, budget, 0, sheet.backwards)?;
        let mut tasks = vec![];
        emit_value(value, &mut tasks, 0, true);
        tasks
    } else if let Some(selection) = &options.initial_match_selection {
        // Apply templates to the items the expression selects, not to the source document.
        let expression = xpath::parse(selection, std::collections::BTreeMap::new())?;
        let selected = xpath::eval(&expression, &root, &globals, budget, 0, sheet.backwards)?;
        let frame = Frame {
            focus: root.clone(),
            env: globals.clone(),
            depth: 0,
            mode: String::new(),
            tunnel: Rc::new(Variables::new()),
            rule: None,
        };
        vec![Task::ApplyArguments(
            focus_sequence(selected),
            initial_mode,
            &[],
            0,
            initial_parameters,
            frame,
            None,
        )]
    } else {
        vec![Task::Apply(
            root,
            0,
            initial_mode,
            Rc::new(initial_parameters),
            None,
        )]
    };
    let run = Run {
        sheet,
        options,
        trees,
        globals,
    };
    let principal_prefix_len = output.value.len();
    let mut result = run_tasks(&run, budget, tasks, output, None)?;
    if budget.principal_output_claimed && result.len() > principal_prefix_len {
        return Err(Diagnostic::new(
            "XTDE1490",
            "the principal result document was produced more than once",
            "run",
        ));
    }
    if budget.principal_output_claimed {
        return Ok(std::mem::take(&mut budget.principal_output));
    }
    if let Some(name) = &sheet.unsupported_encoding {
        return Err(Diagnostic::new(
            "SESU0007",
            format!("unsupported output encoding: {name}"),
            "run",
        ));
    }
    if sheet.undeclare_prefixes && !sheet.text_output && sheet.markup != crate::result::Markup::Html
    {
        return Err(Diagnostic::new(
            "SEPM0010",
            "namespace prefix undeclarations require XML 1.1",
            "run",
        ));
    }
    if let Some(media) = &sheet.media_type {
        crate::result::validate_media_type(media)?;
    }
    if declaration
        && !result.is_empty()
        && !sheet.text_output
        && sheet.markup != crate::result::Markup::Html
        && (sheet.standalone.is_some()
            || sheet.doctype.as_ref().is_some_and(|d| d.system.is_some()))
        && roxmltree::Document::parse_with_options(
            &result,
            roxmltree::ParsingOptions {
                allow_dtd: true,
                ..Default::default()
            },
        )
        .is_err()
    {
        return Err(Diagnostic::new(
            "SEPM0004",
            "standalone or doctype-system requires a well-formed document with one root element",
            "run",
        ));
    }
    if declaration {
        let mut prefix = String::new();
        if sheet.byte_order_mark && sheet.encoding == crate::result::Encoding::Utf8 {
            prefix.push('\u{feff}');
        }
        if !sheet.text_output
            && sheet.markup != crate::result::Markup::Html
            && let Some(header) = crate::result::xml_declaration(
                sheet.encoding,
                sheet.omit_declaration,
                sheet.standalone,
            )?
        {
            prefix.push_str(&header);
        }
        if prefix.len() > limits.max_output_bytes.saturating_sub(result.len()) {
            return Err(Diagnostic::new(
                "XPDY0130",
                "output byte limit exceeded",
                "run",
            ));
        }
        result.insert_str(0, &prefix);
    }
    let result = if sheet.indent && declaration && !sheet.text_output {
        crate::indent::indent(
            &result,
            sheet.markup == crate::result::Markup::Html,
            &sheet.suppress_indentation,
        )
    } else {
        result
    };
    let result = sheet.normalization.apply(&result)?;
    let result = sheet
        .encoding
        .apply(&result, !sheet.text_output, sheet.markup)?;
    if result.len() > limits.max_output_bytes {
        return Err(Diagnostic::new(
            "XPDY0130",
            "output byte limit exceeded",
            "run",
        ));
    }
    Ok(result)
}
pub(crate) fn execute_function<'a>(
    name: &str,
    arity: usize,
    env: &Variables<'a>,
    budget: &mut Budget,
    depth: usize,
) -> Result<Value<'a>, Diagnostic> {
    let runtime = env.runtime.clone().ok_or_else(|| {
        Diagnostic::new(
            "RUST_XSLT_UNSUPPORTED",
            "stylesheet function constructor requires a transformation context",
            "run",
        )
    })?;
    let sheet: &'a Stylesheet = runtime.sheet;
    let function = sheet
        .functions
        .get(&(name.to_owned(), arity))
        .ok_or_else(|| {
            Diagnostic::new(
                "XPST0017",
                "stylesheet function is unavailable in this transformation",
                "run",
            )
        })?;
    let xpath::UserFunctionBody::Constructor(body) = &function.body else {
        return Err(Diagnostic::new(
            "RUST_XSLT_UNSUPPORTED",
            "stylesheet function constructor is unavailable",
            "run",
        ));
    };
    let mut globals: Variables<'a> = env
        .iter()
        .filter_map(|(name, value)| {
            name.strip_prefix(xpath::GLOBAL_PREFIX).map(|plain| {
                [
                    (plain.to_owned(), value.clone()),
                    (name.clone(), value.clone()),
                ]
            })
        })
        .flatten()
        .collect();
    globals.runtime = Some(runtime.clone());
    let run = Run {
        sheet: runtime.sheet,
        options: &runtime.options,
        trees: &runtime.trees,
        globals: Rc::new(globals),
    };
    let frame = Frame {
        focus: Focus {
            item: Item::Absent,
            position: 0,
            size: 0,
        },
        env: Rc::new(env.clone()),
        depth,
        mode: String::new(),
        tunnel: Rc::new(Variables::new()),
        rule: None,
    };
    let mut captured = Vec::new();
    run_tasks(
        &run,
        budget,
        vec![Task::Body(body, 0, frame)],
        Output::document(runtime.options.limits.max_output_bytes),
        Some(&mut captured),
    )?;
    Ok(captured)
}

/// xsl:value-of atomizes its sequence, which is impossible for maps and functions (FOTY0013).
#[inline(never)]
fn reject_function_items(value: &[Item<'_>]) -> Result<(), Diagnostic> {
    if value
        .iter()
        .any(|item| matches!(item, Item::Map(_) | Item::Function(_)))
    {
        return Err(Diagnostic::new(
            "FOTY0013",
            "maps and functions cannot be atomized",
            "run",
        ));
    }
    Ok(())
}
/// Build the tree for a variable body. Kept out of line: the task loop recurses deeply and its
/// frame size matters.
#[inline(never)]
fn construct_binding_tree<'a>(
    trees: &crate::trees::Trees<'a>,
    binding: &Binding,
    xml: String,
    next: &BindNext<'a>,
) -> Result<Value<'a>, Diagnostic> {
    trees.set_next_base(binding.base_uri.as_deref().map(str::to_owned));
    trees.construct(
        xml,
        if matches!(binding.value, BindingValue::Document(_)) {
            None
        } else {
            binding.ty.as_ref()
        },
        next.binding_type_error(binding),
    )
}
fn run_tasks<'a>(
    run: &Run<'a, '_>,
    budget: &mut Budget,
    tasks: Vec<Task<'a>>,
    output: Output,
    raw_result: Option<&mut Value<'a>>,
) -> Result<String, Diagnostic> {
    run_tasks_with_conditionals(run, budget, tasks, output, raw_result, None)
}
fn run_tasks_with_conditionals<'a>(
    run: &Run<'a, '_>,
    budget: &mut Budget,
    tasks: Vec<Task<'a>>,
    output: Output,
    raw_result: Option<&mut Value<'a>>,
    markers: Option<&mut Vec<ConditionalMarker<'a>>>,
) -> Result<String, Diagnostic> {
    // A run that collects its result as a value builds a temporary tree.
    // (An xsl:try body is collected the same way but is not a temporary tree.)
    let temporary = raw_result.is_some() && !std::mem::take(&mut budget.transparent_run);
    if temporary {
        budget.temporary_output += 1;
    }
    let result = run_tasks_inner(run, budget, tasks, output, raw_result, markers);
    if temporary {
        budget.temporary_output -= 1;
    }
    result
}
fn run_tasks_inner<'a>(
    run: &Run<'a, '_>,
    budget: &mut Budget,
    mut tasks: Vec<Task<'a>>,
    mut output: Output,
    raw_result: Option<&mut Value<'a>>,
    markers: Option<&mut Vec<ConditionalMarker<'a>>>,
) -> Result<String, Diagnostic> {
    let sheet = run.sheet;
    let limits = run.options.limits;
    let globals = run.globals.clone();
    let trees = run.trees;
    let mut captures = if raw_result.is_some() {
        vec![RawCapture {
            items: vec![],
            active: true,
            conditional: vec![],
        }]
    } else {
        vec![]
    };
    let mut iterations: Vec<IterationState<'a>> = vec![];
    while let Some(task) = tasks.pop() {
        budget.tick()?;
        match task {
            Task::Enter(t, mut focus, params, depth, mode, rule) => {
                if depth > limits.max_depth {
                    return Err(limit());
                }
                if let Some(declared) = &t.context_item {
                    use crate::compile::ContextUse;
                    let present = !matches!(focus.item, Item::Absent);
                    match declared.usage {
                        ContextUse::Required if !present => {
                            return Err(Diagnostic::new(
                                "XTTE3090",
                                "the template requires a context item",
                                "run",
                            ));
                        }
                        ContextUse::Absent => {
                            focus = Focus {
                                item: Item::Absent,
                                position: 0,
                                size: 0,
                            };
                        }
                        _ => {}
                    }
                    if let (Some(ty), true) = (&declared.ty, present)
                        && !ty.matches(std::slice::from_ref(&focus.item))
                    {
                        // No coercion: the caller's context item must already have the type.
                        return Err(Diagnostic::new(
                            "XTTE0590",
                            "the context item does not match the declared xsl:context-item type",
                            "run",
                        ));
                    }
                }
                tasks.push(Task::Parameters(
                    t,
                    0,
                    params.ordinary,
                    Frame {
                        focus,
                        env: Rc::new((*globals).clone()),
                        depth,
                        mode,
                        tunnel: params.tunnel,
                        rule,
                    },
                ));
            }
            Task::Parameters(t, index, mut supplied, mut frame) => {
                if let Some(p) = t.params.get(index) {
                    let value = if p.tunnel {
                        frame.tunnel.get(&p.name).cloned()
                    } else {
                        supplied.remove(&p.name)
                    };
                    if let Some(mut value) = value {
                        if let Some(ty) = &p.ty {
                            value = ty.convert(value, "XTTE0590")?;
                        }
                        Rc::make_mut(&mut frame.env).insert(p.name.clone(), value);
                        tasks.push(Task::Parameters(t, index + 1, supplied, frame));
                    } else {
                        if p.required || p.implicit_required {
                            return Err(Diagnostic::new(
                                "XTDE0700",
                                format!("required template parameter not supplied: {}", p.name),
                                "run",
                            ));
                        }
                        tasks.push(Task::EvaluateBinding(
                            p,
                            frame,
                            BindNext::Parameter(t, index + 1, supplied),
                        ));
                    }
                } else if let Some(ty) = &t.result_type {
                    let unconstrained = matches!(ty.kind, crate::seqtype::Kind::Item)
                        && ty.min == 0
                        && ty.max == usize::MAX;
                    if unconstrained {
                        tasks.push(Task::Body(&t.body, 0, frame));
                    } else if let [Instruction::Sequence(e)] = t.body.as_slice() {
                        let value =
                            xpath::eval(e, &frame.focus, &frame.env, budget, 0, sheet.backwards)?;
                        emit_value(
                            ty.convert(value, "XTTE0505")?,
                            &mut tasks,
                            frame.depth,
                            true,
                        );
                    } else if crate::compile::raw_result_body(&t.body) {
                        let saved = std::mem::replace(
                            &mut output,
                            Output::document(limits.max_output_bytes),
                        );
                        captures.push(RawCapture {
                            items: vec![],
                            active: true,
                            conditional: vec![],
                        });
                        tasks.push(Task::FinishRawTemplate(ty, saved, frame.depth));
                        tasks.push(Task::Body(&t.body, 0, frame));
                    } else {
                        let saved = std::mem::replace(
                            &mut output,
                            Output::document(limits.max_output_bytes),
                        );
                        let was_raw = suspend_raw(&mut captures);
                        let document = matches!(t.body.as_slice(), [Instruction::Document(_)]);
                        tasks.push(Task::FinishTemplate(
                            ty,
                            saved,
                            frame.depth,
                            document,
                            was_raw,
                        ));
                        if let [Instruction::Document(body)] = t.body.as_slice() {
                            frame.depth += 1;
                            tasks.push(Task::Body(body, 0, frame));
                        } else {
                            tasks.push(Task::Body(&t.body, 0, frame));
                        }
                    }
                } else {
                    tasks.push(Task::Body(&t.body, 0, frame));
                }
            }
            Task::FinishRawAttribute(saved, depth) => {
                output.end()?;
                let xml = std::mem::replace(&mut output, saved).value;
                let value = trees.construct(xml, None, "XTTE0570")?;
                let Item::Node(document) = value[0] else {
                    unreachable!()
                };
                let attribute = document.children().next().unwrap().attributes()[0].detached();
                restore_raw(&mut captures, true);
                emit_value(vec![Item::Node(attribute)], &mut tasks, depth, true);
            }
            Task::FinishRawNamespace(saved, depth, prefix) => {
                output.end()?;
                let xml = std::mem::replace(&mut output, saved).value;
                let value = trees.construct(xml, None, "XTTE0570")?;
                let Item::Node(document) = value[0] else {
                    unreachable!()
                };
                let namespace = document
                    .children()
                    .next()
                    .and_then(|element| {
                        element
                            .namespace_nodes()
                            .into_iter()
                            .find(|node| node.name().1 == prefix)
                    })
                    .ok_or_else(|| {
                        Diagnostic::new("XTDE0920", "the namespace node was not created", "run")
                    })?
                    .detached();
                restore_raw(&mut captures, true);
                emit_value(vec![Item::Node(namespace)], &mut tasks, depth, true);
            }
            Task::FinishRawNode(saved, depth, document) => {
                let xml = std::mem::replace(&mut output, saved).value;
                let nodes = crate::seqtype::SequenceType {
                    kind: crate::seqtype::Kind::Item,
                    min: 0,
                    max: usize::MAX,
                };
                let value =
                    trees.construct(xml, if document { None } else { Some(&nodes) }, "XTTE0570")?;
                restore_raw(&mut captures, true);
                emit_value(value, &mut tasks, depth, true);
            }
            Task::FinishRawText(saved, depth) => {
                let text = std::mem::replace(&mut output, saved).value;
                restore_raw(&mut captures, true);
                emit_value(raw_text(&text, trees, output.max)?, &mut tasks, depth, true);
            }
            Task::FinishRawTemplate(ty, saved, depth) => {
                output = saved;
                let captured = captures.pop().unwrap().items;
                emit_value(ty.convert(captured, "XTTE0505")?, &mut tasks, depth, true);
            }
            Task::FinishTemplate(ty, saved, depth, document, was_raw) => {
                let xml = std::mem::replace(&mut output, saved).value;
                let value =
                    trees.construct(xml, if document { None } else { Some(ty) }, "XTTE0505")?;
                let value = if document {
                    ty.convert(value, "XTTE0505")?
                } else {
                    value
                };
                restore_raw(&mut captures, was_raw);
                emit_value(value, &mut tasks, depth, true);
            }
            Task::ApplyArguments(foci, mode, params, index, args, frame, before) => {
                if let Some(p) = params.get(index) {
                    tasks.push(Task::EvaluateBinding(
                        p,
                        frame,
                        BindNext::ApplyArgument(foci, mode, params, index + 1, args, before),
                    ));
                } else {
                    let args = Rc::new(args);
                    for focus in foci.into_iter().rev() {
                        tasks.push(Task::Apply(
                            focus,
                            frame.depth + 1,
                            mode.clone(),
                            args.clone(),
                            before,
                        ));
                    }
                }
            }
            Task::Arguments(t, params, index, args, frame) => {
                if let Some(p) = params.get(index) {
                    tasks.push(Task::EvaluateBinding(
                        p,
                        frame,
                        BindNext::Argument(t, params, index + 1, args),
                    ));
                } else {
                    tasks.push(Task::Enter(
                        t,
                        frame.focus,
                        args,
                        frame.depth + 1,
                        frame.mode,
                        frame.rule,
                    ));
                }
            }
            Task::EvaluateBinding(binding, frame, next) => match &binding.value {
                BindingValue::Select(e) => {
                    let value =
                        xpath::eval(e, &frame.focus, &frame.env, budget, 0, sheet.backwards)?;
                    complete_binding(binding, value, frame, next, &mut tasks)?;
                }
                BindingValue::Raw(body) => {
                    let saved =
                        std::mem::replace(&mut output, Output::document(limits.max_output_bytes));
                    captures.push(RawCapture {
                        items: vec![],
                        active: true,
                        conditional: vec![],
                    });
                    let mut constructor = frame.clone();
                    constructor.depth += 1;
                    tasks.push(Task::FinishRawBinding(binding, frame, next, saved));
                    tasks.push(Task::Body(body, 0, constructor));
                }
                BindingValue::Body(body) | BindingValue::Document(body) => {
                    let was_raw = suspend_raw(&mut captures);
                    let saved =
                        std::mem::replace(&mut output, Output::document(limits.max_output_bytes));
                    let mut constructor = frame.clone();
                    constructor.depth += 1;
                    tasks.push(Task::FinishBinding(binding, frame, next, saved, was_raw));
                    tasks.push(Task::Body(body, 0, constructor));
                }
            },
            Task::FinishRawBinding(binding, frame, next, saved) => {
                output = saved;
                let captured = captures.pop().unwrap().items;
                complete_binding(binding, captured, frame, next, &mut tasks)?;
            }
            Task::FinishBinding(binding, frame, next, saved, was_raw) => {
                let xml = std::mem::replace(&mut output, saved).value;
                let value = construct_binding_tree(trees, binding, xml, &next)?;
                restore_raw(&mut captures, was_raw);
                complete_binding(binding, value, frame, next, &mut tasks)?;
            }
            Task::Apply(focus, depth, mode, params, before) => {
                if depth > limits.max_depth {
                    return Err(limit());
                }
                let definition = sheet.modes.get(&mode).cloned().unwrap_or_default();
                if matches!(
                    definition.typed,
                    Some(crate::mode::Typed::Required | crate::mode::Typed::Lax)
                ) && matches!(&focus.item, Item::Node(node) if node.is_element() || node.is_attribute())
                {
                    return Err(Diagnostic::new(
                        "XTTE3100",
                        "typed mode cannot process an untyped element or attribute",
                        "run",
                    ));
                }
                let mut best: Option<Rule> = None;
                let mut ambiguous = false;
                let candidates = globals
                    .runtime
                    .as_ref()
                    .expect("runtime is initialized")
                    .templates_for_mode(&mode, budget)?;
                for &ti in candidates.iter() {
                    budget.tick()?;
                    let t = &sheet.templates[ti];
                    if let Some(branches) = &t.pattern {
                        for (bi, b) in branches.iter().enumerate() {
                            let candidate = Rule {
                                precedence: t.precedence,
                                template: ti,
                                branch: if t.priority.is_some() { 0 } else { bi },
                                priority: t.priority.unwrap_or(b.priority),
                            };
                            if before.is_some_and(|bound| !candidate.compare(bound).is_lt()) {
                                continue;
                            }
                            if best.is_some_and(|best| candidate.rank(best).is_lt()) {
                                continue;
                            }
                            if crate::pattern::matches_item(
                                b,
                                &focus.item,
                                &globals,
                                budget,
                                sheet.backwards,
                            )? {
                                if let Some(previous) = best {
                                    if candidate.rank(previous).is_gt() {
                                        ambiguous = false;
                                    } else if candidate.rank(previous).is_eq()
                                        && candidate.template != previous.template
                                    {
                                        ambiguous = true;
                                    }
                                }
                                if best.is_none_or(|best| candidate.compare(best).is_gt()) {
                                    best = Some(candidate);
                                }
                            }
                        }
                    }
                }
                if ambiguous && definition.fail_on_multiple == Some(true) {
                    return Err(Diagnostic::new(
                        "XTDE0540",
                        "multiple template rules match at the highest priority",
                        "run",
                    ));
                }
                if let Some(rule) = best {
                    tasks.push(Task::Enter(
                        &sheet.templates[rule.template],
                        focus,
                        (*params).clone(),
                        depth,
                        mode,
                        Some(rule),
                    ));
                } else {
                    use crate::mode::OnNoMatch as P;
                    let policy = definition.policy();
                    if policy == P::Fail {
                        return Err(Diagnostic::new(
                            "XTDE0555",
                            "no matching template rule",
                            "run",
                        ));
                    }
                    let Item::Node(node) = focus.item else {
                        match policy {
                            P::DeepCopy | P::ShallowCopy => {
                                emit_value(vec![focus.item], &mut tasks, depth, true)
                            }
                            P::TextOnlyCopy | P::ShallowSkip => match focus.item {
                                Item::Array(members) => {
                                    let members = members.iter().flatten().cloned().collect();
                                    for member_focus in focus_sequence(members).into_iter().rev() {
                                        tasks.push(Task::Apply(
                                            member_focus,
                                            depth + 1,
                                            mode.clone(),
                                            params.clone(),
                                            None,
                                        ));
                                    }
                                }
                                Item::Map(_) | Item::Function(_) | Item::Absent => {}
                                atomic if policy == P::TextOnlyCopy => {
                                    let text = atomic.string();
                                    if raw_active(&captures) {
                                        captures.last_mut().unwrap().items.extend(raw_text(
                                            &text,
                                            trees,
                                            limits.max_output_bytes,
                                        )?);
                                    } else {
                                        output.text(&text)?;
                                    }
                                }
                                _ => {}
                            },
                            _ => {}
                        }
                        continue;
                    };
                    if policy == P::DeepCopy {
                        if raw_active(&captures) {
                            tasks.push(Task::RawCopy(Item::Node(node), depth, true));
                        } else {
                            tasks.push(Task::DeepCopy(node, depth, true));
                        }
                        continue;
                    }
                    // Even deep-skip descends through a document node.
                    if policy == P::DeepSkip && !node.is_document() {
                        continue;
                    }
                    if node.is_document() || node.is_element() {
                        if policy == P::ShallowCopy && raw_active(&captures) {
                            begin_raw_node(
                                &mut output,
                                &mut captures,
                                &mut tasks,
                                depth,
                                node.is_document(),
                            );
                        }
                        if policy == P::ShallowCopy && node.is_element() {
                            output.start(result::source_element(node.raw, false))?;
                            tasks.push(Task::Close);
                        }
                        let inherited = if sheet.backwards {
                            Rc::new(Supplied::inherited(params.tunnel.clone()))
                        } else {
                            params
                        };
                        let children = node.children().map(Item::Node).collect();
                        for f in focus_sequence(children).into_iter().rev() {
                            tasks.push(Task::Apply(
                                f,
                                depth + 1,
                                mode.clone(),
                                inherited.clone(),
                                None,
                            ));
                        }
                        if matches!(policy, P::ShallowSkip | P::ShallowCopy) {
                            let attributes =
                                node.attributes().into_iter().map(Item::Node).collect();
                            for f in focus_sequence(attributes).into_iter().rev() {
                                tasks.push(Task::Apply(
                                    f,
                                    depth + 1,
                                    mode.clone(),
                                    inherited.clone(),
                                    None,
                                ));
                            }
                        }
                    } else if policy == P::ShallowCopy {
                        if raw_active(&captures) {
                            tasks.push(Task::RawCopy(Item::Node(node), depth, true));
                        } else {
                            copied_leaf(node, &mut output)?;
                        }
                    } else if policy == P::TextOnlyCopy && (node.is_text() || node.is_attribute()) {
                        if raw_active(&captures) {
                            captures.last_mut().unwrap().items.extend(raw_text(
                                &node.string(),
                                trees,
                                limits.max_output_bytes,
                            )?);
                        } else {
                            output.text(&node.string())?;
                        }
                    }
                }
            }
            Task::Body(body, i, frame) => {
                if frame.depth > limits.max_depth {
                    return Err(limit());
                }
                let Some(instruction) = body.get(i) else {
                    continue;
                };
                if let Instruction::Bind(b) = instruction {
                    tasks.push(Task::EvaluateBinding(
                        b,
                        frame,
                        BindNext::Local(body, i + 1),
                    ));
                    continue;
                }
                if raw_active(&captures)
                    && !matches!(
                        instruction,
                        Instruction::Sequence(_)
                            | Instruction::MapEntry { .. }
                            | Instruction::Map(_)
                            | Instruction::CopyOf(..)
                            | Instruction::Copy { .. }
                            | Instruction::Apply(..)
                            | Instruction::Call(..)
                            | Instruction::NextMatch(_)
                            | Instruction::ApplyImports(_)
                            | Instruction::ForEach(..)
                            | Instruction::ForEachGroup(..)
                            | Instruction::AnalyzeString { .. }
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
                            | Instruction::Message(..)
                            | Instruction::AssertFailure(_)
                            | Instruction::Try { .. }
                            | Instruction::If(..)
                            | Instruction::Choose(_)
                            | Instruction::Element { .. }
                            | Instruction::ComputedElement(..)
                            | Instruction::Document(_)
                            | Instruction::Text(_)
                            | Instruction::TextValue(_)
                            | Instruction::Value(..)
                            | Instruction::Unescaped(_)
                            | Instruction::ValueBody(_)
                            | Instruction::Comment(_)
                            | Instruction::Pi(..)
                            | Instruction::Attribute(..)
                    )
                {
                    return Err(Diagnostic::new(
                        "RUST_XSLT_UNSUPPORTED",
                        "raw constructed-node collection is not implemented",
                        "run",
                    ));
                }
                tasks.push(Task::Body(body, i + 1, frame.clone()));
                let Frame {
                    focus,
                    env,
                    depth,
                    mode,
                    tunnel,
                    rule,
                } = frame;
                match instruction {
                    Instruction::ValueBody(content) => {
                        let frame = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel,
                            rule,
                        };
                        if raw_active(&captures) {
                            let max = output.max;
                            let saved = std::mem::replace(&mut output, Output::new(max, true));
                            suspend_raw(&mut captures);
                            tasks.push(Task::FinishRawText(saved, depth));
                        }
                        capture(
                            content,
                            Capture::Text,
                            frame,
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::Map(body) => {
                        if TRY_DEPTH.with(|depth| depth.get()) >= 32 {
                            return Err(limit());
                        }
                        let inner = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel,
                            rule,
                        };
                        let mut values = Vec::new();
                        TRY_DEPTH.with(|depth| depth.set(depth.get() + 1));
                        let result = run_tasks(
                            run,
                            budget,
                            vec![Task::Body(body, 0, inner)],
                            Output::document(limits.max_output_bytes),
                            Some(&mut values),
                        );
                        TRY_DEPTH.with(|depth| depth.set(depth.get() - 1));
                        result?;
                        let merged = crate::maps::xslt_map(values, budget)?;
                        emit_value(merged, &mut tasks, depth, true);
                    }
                    Instruction::MapEntry { key, body } => {
                        let keys = xpath::eval(key, &focus, &env, budget, 0, sheet.backwards)?;
                        let key = crate::maps::key(&keys)?;
                        if TRY_DEPTH.with(|depth| depth.get()) >= 32 {
                            return Err(limit());
                        }
                        let inner = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel,
                            rule,
                        };
                        let mut values = Vec::new();
                        TRY_DEPTH.with(|depth| depth.set(depth.get() + 1));
                        let result = run_tasks(
                            run,
                            budget,
                            vec![Task::Body(body, 0, inner)],
                            Output::document(limits.max_output_bytes),
                            Some(&mut values),
                        );
                        TRY_DEPTH.with(|depth| depth.set(depth.get() - 1));
                        result?;
                        let mut map = xpath::MapValue::default();
                        map.insert(key, values);
                        emit_value(vec![Item::Map(Rc::new(map))], &mut tasks, depth, true);
                    }
                    Instruction::ComputedElement(n, inherit, body) => {
                        let frame = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        let name = computed_name(n, false, &frame, budget, sheet.backwards)?;
                        if raw_active(&captures) {
                            begin_raw_node(&mut output, &mut captures, &mut tasks, depth, false);
                        }
                        output.start(result::Element {
                            name,
                            namespaces: Default::default(),
                            attributes: vec![],
                            inherit_namespaces: *inherit,
                        })?;
                        tasks.push(Task::Close);
                        tasks.push(Task::Body(body, 0, frame));
                    }
                    Instruction::Attribute(n, content) => {
                        let frame = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        let name = computed_name(n, true, &frame, budget, sheet.backwards)?;
                        if raw_active(&captures) {
                            begin_raw_attribute(&mut output, &mut captures, &mut tasks, depth)?;
                        }
                        capture(
                            content,
                            Capture::Attribute(name),
                            frame,
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::Comment(content) => {
                        if raw_active(&captures) {
                            begin_raw_node(&mut output, &mut captures, &mut tasks, depth, false);
                        }
                        capture(
                            content,
                            Capture::Comment,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::AssertFailure(content) => {
                        let was_raw = suspend_raw(&mut captures);
                        tasks.push(Task::RestoreRaw(was_raw));
                        capture(
                            content,
                            Capture::Assertion,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::Message(content, terminate, error_code) => {
                        let terminate = &match terminate {
                            crate::compile::Terminate::Fixed(value) => *value,
                            crate::compile::Terminate::Dynamic(template) => {
                                let text = parts(template, &focus, &env, budget, sheet.backwards)?;
                                match text.trim() {
                                    "yes" | "true" | "1" => true,
                                    "no" | "false" | "0" => false,
                                    _ => {
                                        return Err(Diagnostic::new(
                                            "XTDE0030",
                                            "invalid value for the terminate attribute",
                                            "run",
                                        ));
                                    }
                                }
                            }
                        };
                        let code = match error_code {
                            Some((parts_list, bindings)) if *terminate => {
                                let text =
                                    parts(parts_list, &focus, &env, budget, sheet.backwards)?;
                                // A value that is not a valid QName falls back to XTMM9000.
                                crate::qname::resolve(text.trim(), bindings, "XTDE0030")
                                    .ok()
                                    .map(|canonical| {
                                        if let Some(bare) = canonical
                                            .strip_prefix("Q{http://www.w3.org/2005/xqt-errors}")
                                        {
                                            bare.to_owned()
                                        } else if canonical.starts_with("Q{") {
                                            canonical
                                        } else {
                                            format!("Q{{}}{canonical}")
                                        }
                                    })
                            }
                            _ => None,
                        };
                        let was_raw = suspend_raw(&mut captures);
                        tasks.push(Task::RestoreRaw(was_raw));
                        capture(
                            content,
                            Capture::Message(*terminate, code),
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::Pi(n, content) => {
                        let name = parts(n, &focus, &env, budget, sheet.backwards)?;
                        let name = name.trim().to_owned();
                        if !ncname(&name) || name.eq_ignore_ascii_case("xml") {
                            return Err(Diagnostic::new(
                                "XTDE0890",
                                "invalid processing-instruction target",
                                "run",
                            ));
                        }
                        if raw_active(&captures) {
                            begin_raw_node(&mut output, &mut captures, &mut tasks, depth, false);
                        }
                        capture(
                            content,
                            Capture::Pi(name),
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::Bind(_) => unreachable!(),
                    Instruction::TextValue(items) => {
                        let text = parts(items, &focus, &env, budget, sheet.backwards)?;
                        if raw_active(&captures) {
                            captures
                                .last_mut()
                                .unwrap()
                                .items
                                .extend(raw_text(&text, trees, output.max)?);
                        } else {
                            output.text(&text)?;
                        }
                    }
                    Instruction::Text(t) => {
                        if raw_active(&captures) {
                            captures
                                .last_mut()
                                .unwrap()
                                .items
                                .extend(raw_text(t, trees, output.max)?);
                        } else {
                            output.text(t)?;
                        }
                    }
                    Instruction::Value(e, separator, local_backwards) => {
                        let backwards = local_backwards.unwrap_or(sheet.backwards);
                        let mut v = xpath::eval(e, &focus, &env, budget, 0, backwards)?;
                        if backwards && separator.is_none() {
                            v.truncate(1);
                        }
                        let separator = separator
                            .as_ref()
                            .map(|es| parts(es, &focus, &env, budget, backwards))
                            .transpose()?
                            .unwrap_or_else(|| " ".into());
                        for _ in &v {
                            budget.tick()?;
                        }
                        reject_function_items(&v)?;
                        let text = xpath::simple_string(
                            &v,
                            &separator,
                            output.max.saturating_sub(output.value.len()),
                            backwards,
                        )?;
                        if raw_active(&captures) {
                            captures
                                .last_mut()
                                .unwrap()
                                .items
                                .extend(raw_text(&text, trees, output.max)?);
                        } else {
                            output.text(&text)?;
                        }
                    }
                    Instruction::Apply(e, target_mode, sorts, params) => {
                        let value = xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                        let value =
                            crate::sort::sort(value, sorts, &env, &focus, budget, sheet.backwards)?;
                        let target_mode = if target_mode == "#current" {
                            mode.clone()
                        } else {
                            target_mode.clone()
                        };
                        tasks.push(Task::ApplyArguments(
                            focus_sequence(value),
                            target_mode,
                            params,
                            0,
                            Supplied::inherited(tunnel.clone()),
                            Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            None,
                        ));
                    }
                    Instruction::CopyOf(e, _) | Instruction::Sequence(e) => {
                        let namespaces = match instruction {
                            Instruction::CopyOf(_, value) => *value,
                            _ => true,
                        };
                        let value = xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                        if raw_active(&captures) && matches!(instruction, Instruction::CopyOf(..)) {
                            for item in value.into_iter().rev() {
                                tasks.push(Task::RawCopy(item, depth, namespaces));
                            }
                        } else {
                            emit_value(value, &mut tasks, depth, namespaces);
                        }
                    }
                    Instruction::Copy {
                        select,
                        namespaces,
                        inherit,
                        sets,
                        body,
                    } => {
                        let mut focus = focus;
                        if let Some(e) = select {
                            let value = xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                            if value.is_empty() {
                                continue;
                            }
                            if value.len() != 1 {
                                return Err(Diagnostic::new(
                                    "XTTE3180",
                                    "copy select requires at most one item",
                                    "run",
                                ));
                            }
                            focus = Focus {
                                item: value.into_iter().next().unwrap(),
                                position: 1,
                                size: 1,
                            };
                        }
                        let rule = if select.is_some() { None } else { rule };
                        let raw_copy = raw_active(&captures);
                        if raw_copy {
                            match &focus.item {
                                Item::Node(n) if n.is_element() || n.is_document() => {
                                    begin_raw_node(
                                        &mut output,
                                        &mut captures,
                                        &mut tasks,
                                        depth,
                                        n.is_document(),
                                    );
                                }
                                Item::Absent => {}
                                item => {
                                    tasks.push(Task::RawCopy(item.clone(), depth, *namespaces));
                                    continue;
                                }
                            }
                        }
                        match focus.item.clone() {
                            Item::Node(n) if n.is_element() => {
                                let mut element = result::source_element(n.raw, false);
                                if !namespaces {
                                    element.namespaces.clear();
                                }
                                element.inherit_namespaces = *inherit;
                                output.start(element)?;
                                tasks.push(Task::Close);
                                let frame = Frame {
                                    focus,
                                    env,
                                    depth: depth + 1,
                                    mode,
                                    tunnel: tunnel.clone(),
                                    rule,
                                };
                                tasks.push(Task::Body(body, 0, frame.clone()));
                                tasks.push(Task::Body(sets, 0, frame));
                            }
                            Item::Node(n) if n.is_document() => {
                                if !raw_copy {
                                    let saved = std::mem::replace(
                                        &mut output,
                                        Output::document(limits.max_output_bytes),
                                    );
                                    tasks.push(Task::FinishDocument(saved, depth));
                                }
                                tasks.push(Task::Body(
                                    body,
                                    0,
                                    Frame {
                                        focus,
                                        env,
                                        depth: depth + 1,
                                        mode,
                                        tunnel: tunnel.clone(),
                                        rule,
                                    },
                                ));
                            }
                            Item::Node(n) => copied_leaf(n, &mut output)?,
                            Item::Absent => {
                                return Err(Diagnostic::new(
                                    "XTTE0945",
                                    "copy requires a context item",
                                    "run",
                                ));
                            }
                            Item::Array(members) => {
                                if depth > limits.max_depth {
                                    return Err(limit());
                                }
                                emit_value(
                                    members.iter().flatten().cloned().collect(),
                                    &mut tasks,
                                    depth + 1,
                                    *namespaces,
                                );
                            }
                            Item::Map(_) | Item::Function(_) => {
                                return Err(Diagnostic::new(
                                    "XTDE0450",
                                    "a function item cannot be added to a constructed tree",
                                    "run",
                                ));
                            }
                            atomic => output.atomic(&atomic.string_compat(sheet.backwards))?,
                        }
                    }
                    Instruction::Document(body) => {
                        if raw_active(&captures) {
                            begin_raw_node(&mut output, &mut captures, &mut tasks, depth, true);
                            tasks.push(Task::Body(
                                body,
                                0,
                                Frame {
                                    focus,
                                    env,
                                    depth: depth + 1,
                                    mode,
                                    tunnel,
                                    rule,
                                },
                            ));
                            continue;
                        }
                        let saved = std::mem::replace(
                            &mut output,
                            Output::document(limits.max_output_bytes),
                        );
                        tasks.push(Task::FinishDocument(saved, depth));
                        tasks.push(Task::Body(
                            body,
                            0,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                        ));
                    }
                    Instruction::ForEach(e, sorts, body) => {
                        let value = xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                        let value =
                            crate::sort::sort(value, sorts, &env, &focus, budget, sheet.backwards)?;
                        for f in focus_sequence(value).into_iter().rev() {
                            tasks.push(Task::Body(
                                body,
                                0,
                                Frame {
                                    focus: f,
                                    env: env.clone(),
                                    depth: depth + 1,
                                    mode: mode.clone(),
                                    tunnel: tunnel.clone(),
                                    rule: None,
                                },
                            ));
                        }
                    }
                    Instruction::Namespace(name, content) => {
                        let prefix = parts(name, &focus, &env, budget, sheet.backwards)?;
                        let prefix = prefix.trim().to_owned();
                        if !prefix.is_empty()
                            && (!crate::qname::xml_ncname(&prefix) || prefix == "xmlns")
                        {
                            return Err(Diagnostic::new(
                                "XTDE0920",
                                format!("invalid namespace prefix: {prefix}"),
                                "run",
                            ));
                        }
                        if raw_active(&captures) {
                            begin_raw_namespace(
                                &mut output,
                                &mut captures,
                                &mut tasks,
                                depth,
                                &prefix,
                            )?;
                        }
                        capture(
                            content,
                            Capture::Namespace(prefix),
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                            sheet,
                            budget,
                            &mut output,
                            &mut tasks,
                        )?;
                    }
                    Instruction::ResultDocument(spec) => {
                        use crate::result::Markup;
                        if TRY_DEPTH.with(|d| d.get()) >= 32 {
                            return Err(limit());
                        }
                        if budget.temporary_output > 0 || output.is_temporary() {
                            return Err(Diagnostic::new(
                                "XTDE1480",
                                "xsl:result-document was evaluated while building a temporary tree",
                                "run",
                            ));
                        }
                        let href = parts(&spec.href, &focus, &env, budget, sheet.backwards)?;
                        let mut extra_cdata = Vec::new();
                        if let Some((value, bindings)) = &spec.cdata {
                            let value = parts(value, &focus, &env, budget, sheet.backwards)?;
                            for name in value
                                .split([' ', '\t', '\r', '\n'])
                                .filter(|name| !name.is_empty())
                            {
                                extra_cdata.push(
                                    crate::qname::resolve_element(name, bindings, "XTDE0030")
                                        .map_err(|mut error| {
                                            error.code = "XTDE0030".into();
                                            error.phase = "run";
                                            error
                                        })?,
                                );
                            }
                        }
                        if href.is_empty() {
                            if budget.principal_output_claimed {
                                return Err(Diagnostic::new(
                                    "XTDE1490",
                                    "the principal result document was produced more than once",
                                    "run",
                                ));
                            }
                            budget.principal_output_claimed = true;
                        }
                        if !href.is_empty() && !budget.result_destinations.insert(href.clone()) {
                            return Err(Diagnostic::new(
                                "XTDE1490",
                                format!("two result documents for {href}"),
                                "run",
                            ));
                        }
                        let format = match &spec.format {
                            Some((format, namespaces)) => {
                                let name = parts(format, &focus, &env, budget, sheet.backwards)?;
                                crate::qname::resolve(name.trim(), namespaces, "XTDE1460").map_err(
                                    |mut error| {
                                        error.code = "XTDE1460".into();
                                        error.phase = "run";
                                        error
                                    },
                                )?
                            }
                            None => String::new(),
                        };
                        let settings = sheet.outputs.get(&format).ok_or_else(|| {
                            Diagnostic::new(
                                "XTDE1460",
                                format!("unknown output definition: {format}"),
                                "run",
                            )
                        })?;
                        let mut character_map = (*settings.char_map).clone();
                        for name in &spec.character_maps {
                            let map = sheet.character_maps.get(name).ok_or_else(|| {
                                Diagnostic::new(
                                    "XTSE1590",
                                    format!("unknown character map: {name}"),
                                    "compile",
                                )
                            })?;
                            character_map
                                .extend(map.iter().map(|(key, value)| (*key, value.clone())));
                        }
                        let default_method = if settings.text_output {
                            "text"
                        } else {
                            match settings.markup {
                                Markup::Html => "html",
                                Markup::Xhtml => "xhtml",
                                Markup::Xml => "xml",
                            }
                        };
                        let method_override = spec
                            .method
                            .as_ref()
                            .map(|value| parts(value, &focus, &env, budget, sheet.backwards))
                            .transpose()?;
                        let method = method_override
                            .as_deref()
                            .map(str::trim)
                            .unwrap_or(default_method);
                        if !matches!(method, "xml" | "html" | "xhtml" | "text") {
                            return Err(Diagnostic::new(
                                "RUST_XSLT_UNSUPPORTED",
                                format!("unsupported result document method: {method}"),
                                "run",
                            ));
                        }
                        if let Some(version) = &spec.output_version {
                            let version = parts(version, &focus, &env, budget, sheet.backwards)?;
                            if method != "text"
                                && !(matches!(method, "xml" | "xhtml") && version.trim() == "1.0")
                            {
                                return Err(Diagnostic::new(
                                    "RUST_XSLT_UNSUPPORTED",
                                    format!("unsupported {method} output version: {version}"),
                                    "run",
                                ));
                            }
                        }
                        let text_method = method == "text";
                        let markup = match method {
                            "html" => Markup::Html,
                            "xhtml" => Markup::Xhtml,
                            _ => Markup::Xml,
                        };
                        let mut flag =
                            |name: &str,
                             value: &Option<Vec<xpath::Expr>>|
                             -> Result<Option<bool>, Diagnostic> {
                                value
                                    .as_ref()
                                    .map(|value| {
                                        let value =
                                            parts(value, &focus, &env, budget, sheet.backwards)?;
                                        match value.trim() {
                                            "yes" | "true" | "1" => Ok(true),
                                            "no" | "false" | "0" => Ok(false),
                                            _ => Err(Diagnostic::new(
                                                "XTDE0030",
                                                format!(
                                                    "invalid {name} serialization value: {value}"
                                                ),
                                                "run",
                                            )),
                                        }
                                    })
                                    .transpose()
                            };
                        let indent_override = flag("indent", &spec.indent)?;
                        let undeclare = flag("undeclare-prefixes", &spec.undeclare_prefixes)?
                            .unwrap_or(settings.undeclare_prefixes);
                        if undeclare && matches!(method, "xml" | "xhtml") {
                            return Err(Diagnostic::new(
                                "SEPM0010",
                                "namespace prefix undeclarations require XML 1.1",
                                "run",
                            ));
                        }
                        let metadata_override =
                            flag("include-content-type", &spec.include_content_type)?;
                        let uri_override =
                            flag("escape-uri-attributes", &spec.escape_uri_attributes)?;
                        let omit_override = flag("omit-xml-declaration", &spec.omit_declaration)?;
                        let bom_override = flag("byte-order-mark", &spec.byte_order_mark)?;
                        let standalone_override = spec
                            .standalone
                            .as_ref()
                            .map(|value| {
                                let value = parts(value, &focus, &env, budget, sheet.backwards)?;
                                match value.trim() {
                                    "omit" => Ok(None),
                                    "yes" | "true" | "1" => Ok(Some(true)),
                                    "no" | "false" | "0" => Ok(Some(false)),
                                    _ => Err(Diagnostic::new(
                                        "XTDE0030",
                                        "invalid standalone serialization attribute",
                                        "run",
                                    )),
                                }
                            })
                            .transpose()?;
                        let encoding_override = spec
                            .encoding
                            .as_ref()
                            .map(|value| {
                                let value = parts(value, &focus, &env, budget, sheet.backwards)?;
                                crate::result::Encoding::parse(value.trim()).ok_or_else(|| {
                                    Diagnostic::new(
                                        "SESU0007",
                                        format!("unsupported output encoding: {value}"),
                                        "run",
                                    )
                                })
                            })
                            .transpose()?;
                        if encoding_override.is_none()
                            && let Some(name) = &settings.unsupported_encoding
                        {
                            return Err(Diagnostic::new(
                                "SESU0007",
                                format!("unsupported output encoding: {name}"),
                                "run",
                            ));
                        }
                        let encoding = encoding_override.unwrap_or(settings.encoding);
                        let indent = indent_override.unwrap_or(settings.indent);
                        let mut doctype = settings.doctype.clone();
                        if spec.doctype_public.is_some() || spec.doctype_system.is_some() {
                            let inherited = doctype.unwrap_or_default();
                            let system = spec
                                .doctype_system
                                .as_ref()
                                .map(|value| parts(value, &focus, &env, budget, sheet.backwards))
                                .transpose()?
                                .or(inherited.system);
                            let public = spec
                                .doctype_public
                                .as_ref()
                                .map(|value| parts(value, &focus, &env, budget, sheet.backwards))
                                .transpose()?
                                .or(inherited.public);
                            let html5 = inherited.html5 && public.is_none() && system.is_none();
                            doctype = Some(crate::result::Doctype {
                                public,
                                system,
                                html5,
                            });
                        }
                        let media = spec
                            .media_type
                            .as_ref()
                            .map(|value| parts(value, &focus, &env, budget, sheet.backwards))
                            .transpose()?
                            .or(settings.media_type.clone())
                            .unwrap_or_else(|| "text/html".into());
                        crate::result::validate_media_type(&media)?;
                        let item_separator = match &spec.item_separator {
                            Some(value) => {
                                Some(parts(value, &focus, &env, budget, sheet.backwards)?)
                                    .filter(|value| value != "#absent")
                            }
                            None => settings.item_separator.clone(),
                        };
                        let nested = Output::new(limits.max_output_bytes, text_method)
                            .with_serialization(markup, doctype)
                            .with_metadata(crate::result::Metadata {
                                enabled: metadata_override.unwrap_or(settings.include_content_type),
                                media,
                                encoding,
                            })
                            .with_uri_escaping(
                                uri_override.unwrap_or(settings.escape_uri_attributes),
                            )
                            .with_cdata(std::sync::Arc::new(
                                settings
                                    .cdata_elements
                                    .iter()
                                    .cloned()
                                    .chain(extra_cdata.iter().cloned())
                                    .collect(),
                            ))
                            .with_item_separator(item_separator)
                            .with_char_map(std::sync::Arc::new(character_map));
                        let inner = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        TRY_DEPTH.with(|d| d.set(d.get() + 1));
                        let result = run_tasks(
                            run,
                            budget,
                            vec![Task::Body(&spec.body, 0, inner)],
                            nested,
                            None,
                        );
                        TRY_DEPTH.with(|d| d.set(d.get() - 1));
                        let mut content = result?;
                        if indent && !text_method {
                            content = crate::indent::indent(
                                &content,
                                markup == Markup::Html,
                                &spec.suppress_indentation,
                            );
                        }
                        let omit = omit_override
                            .or(settings.omit_specified.then_some(settings.omit_declaration))
                            .unwrap_or(method == "html" || text_method);
                        if !text_method
                            && markup != Markup::Html
                            && let Some(header) = crate::result::xml_declaration(
                                encoding,
                                omit,
                                standalone_override.unwrap_or(settings.standalone),
                            )?
                        {
                            content = format!("{header}{content}");
                            if indent {
                                content = content.replacen("?><", "?>\n<", 1);
                            }
                        }
                        content = encoding.apply(&content, !text_method, markup)?;
                        if bom_override.unwrap_or(settings.byte_order_mark)
                            && encoding == crate::result::Encoding::Utf8
                        {
                            content.insert(0, '\u{feff}');
                        }
                        if content.len() > limits.max_output_bytes {
                            return Err(Diagnostic::new(
                                "XPDY0130",
                                "output byte limit exceeded",
                                "run",
                            ));
                        }
                        if href.is_empty() {
                            budget.principal_output = content;
                        } else {
                            budget.secondary.push((href, content));
                        }
                    }
                    Instruction::OnEmpty(body) | Instruction::OnNonEmpty(body) => {
                        let Some(capture) = captures.last_mut().filter(|capture| capture.active)
                        else {
                            return Err(Diagnostic::new(
                                "XTSE3185",
                                "conditional content requires a sequence constructor",
                                "run",
                            ));
                        };
                        capture.conditional.push(ConditionalMarker {
                            position: capture.items.len(),
                            body,
                            frame: Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel,
                                rule,
                            },
                            on_empty: matches!(instruction, Instruction::OnEmpty(_)),
                        });
                    }
                    Instruction::Populated { main, has_on_empty } => {
                        if TRY_DEPTH.with(|d| d.get()) >= 32 {
                            return Err(limit());
                        }
                        let nested = Output::new(
                            output.max.saturating_sub(output.value.len()),
                            sheet.text_output,
                        )
                        .with_document_content(output.document_content())
                        .with_serialization(output.serialization().0, None)
                        .with_uri_escaping(output.uri_escaping())
                        .with_metadata(output.metadata())
                        .with_parent_head(output.in_head())
                        .with_cdata(output.cdata())
                        .with_char_map(output.char_map());
                        let inner = Frame {
                            focus: focus.clone(),
                            env: env.clone(),
                            depth: depth + 1,
                            mode: mode.clone(),
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        TRY_DEPTH.with(|d| d.set(d.get() + 1));
                        let mut items = Vec::new();
                        budget.transparent_run = true;
                        let mut markers = Vec::new();
                        let result = run_tasks_with_conditionals(
                            run,
                            budget,
                            vec![Task::Body(main, 0, inner)],
                            nested,
                            Some(&mut items),
                            Some(&mut markers),
                        );
                        TRY_DEPTH.with(|d| d.set(d.get() - 1));
                        result?;
                        let empty = items.iter().all(vacuous);
                        if empty && *has_on_empty {
                            for marker in markers.into_iter().rev().filter(|marker| marker.on_empty)
                            {
                                tasks.push(Task::Body(marker.body, 0, marker.frame));
                            }
                        } else if empty {
                            emit_value(items, &mut tasks, depth, true);
                        } else {
                            let mut end = items.len();
                            for marker in
                                markers.into_iter().rev().filter(|marker| !marker.on_empty)
                            {
                                emit_value(
                                    items[marker.position..end].to_vec(),
                                    &mut tasks,
                                    depth,
                                    true,
                                );
                                tasks.push(Task::Body(marker.body, 0, marker.frame));
                                end = marker.position;
                            }
                            emit_value(items[..end].to_vec(), &mut tasks, depth, true);
                        }
                    }
                    Instruction::WherePopulated(content) => {
                        if TRY_DEPTH.with(|d| d.get()) >= 32 {
                            return Err(limit());
                        }
                        let nested = Output::new(
                            output.max.saturating_sub(output.value.len()),
                            sheet.text_output,
                        )
                        .with_serialization(output.serialization().0, None)
                        .with_uri_escaping(output.uri_escaping())
                        .with_metadata(output.metadata())
                        .with_parent_head(output.in_head())
                        .with_cdata(output.cdata())
                        .with_char_map(output.char_map());
                        let inner = Frame {
                            focus,
                            env,
                            depth: depth + 1,
                            mode,
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        TRY_DEPTH.with(|d| d.set(d.get() + 1));
                        budget.transparent_run = true;
                        let mut items = Vec::new();
                        let result = run_tasks(
                            run,
                            budget,
                            vec![Task::Body(content, 0, inner)],
                            nested,
                            Some(&mut items),
                        );
                        TRY_DEPTH.with(|d| d.set(d.get() - 1));
                        result?;
                        items.retain(|item| !deemed_empty(item));
                        emit_value(items, &mut tasks, depth, true);
                    }
                    Instruction::Number(spec) => {
                        let text = number_text(spec, &focus, &env, budget, sheet.backwards)?;
                        if raw_active(&captures) {
                            captures
                                .last_mut()
                                .unwrap()
                                .items
                                .extend(raw_text(&text, trees, output.max)?);
                        } else {
                            output.text(&text)?;
                        }
                    }
                    Instruction::Try {
                        body: try_body,
                        catches,
                    } => {
                        if TRY_DEPTH.with(|d| d.get()) >= 32 {
                            return Err(limit());
                        }
                        let nested = Output::new(
                            output.max.saturating_sub(output.value.len()),
                            sheet.text_output,
                        )
                        .with_serialization(output.serialization().0, None)
                        .with_uri_escaping(output.uri_escaping())
                        .with_metadata(output.metadata())
                        .with_parent_head(output.in_head())
                        .with_cdata(output.cdata())
                        .with_char_map(output.char_map());
                        let try_frame = Frame {
                            focus: focus.clone(),
                            env: env.clone(),
                            depth: depth + 1,
                            mode: mode.clone(),
                            tunnel: tunnel.clone(),
                            rule,
                        };
                        let mut items = Vec::new();
                        TRY_DEPTH.with(|d| d.set(d.get() + 1));
                        budget.transparent_run = true;
                        let result = run_tasks(
                            run,
                            budget,
                            vec![Task::Body(try_body, 0, try_frame)],
                            nested,
                            Some(&mut items),
                        );
                        TRY_DEPTH.with(|d| d.set(d.get() - 1));
                        match result {
                            Ok(_) => emit_value(items, &mut tasks, depth, true),
                            Err(error) => {
                                // Resource limits are not recoverable errors.
                                let Some(catch) = catches
                                    .iter()
                                    .find(|c| error.code != "XPDY0130" && catch_matches(c, &error))
                                else {
                                    return Err(error);
                                };
                                let (uri, local) = error_name(&error.code);
                                let mut inner = (*env).clone();
                                let name = |n: &str| {
                                    format!("Q{{{}}}{n}", crate::compile::ERROR_NAMESPACE)
                                };
                                inner.insert(
                                    name("code"),
                                    vec![Item::QName(crate::qname::AtomicQName::new(
                                        &uri, &local,
                                    )?)],
                                );
                                inner.insert(
                                    name("description"),
                                    vec![Item::String(error.message.clone())],
                                );
                                inner.insert(name("value"), vec![]);
                                inner.insert(name("module"), vec![]);
                                inner.insert(
                                    name("line-number"),
                                    vec![Item::Number(crate::number::Number::from(
                                        error.line as usize,
                                    ))],
                                );
                                inner.insert(
                                    name("column-number"),
                                    vec![Item::Number(crate::number::Number::from(
                                        error.column as usize,
                                    ))],
                                );
                                inner.insert(name("additional"), vec![]);
                                tasks.push(Task::Body(
                                    &catch.body,
                                    0,
                                    Frame {
                                        focus,
                                        env: Rc::new(inner),
                                        depth: depth + 1,
                                        mode,
                                        tunnel,
                                        rule,
                                    },
                                ));
                            }
                        }
                    }
                    Instruction::Iterate { select, params, .. } => {
                        let items = xpath::eval(select, &focus, &env, budget, 0, sheet.backwards)?;
                        let mut initial = Variables::new();
                        for p in params {
                            let BindingValue::Select(e) = &p.value else {
                                unreachable!()
                            };
                            let mut value =
                                xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                            if let Some(ty) = &p.ty {
                                value = ty.convert(value, "XTTE0570")?;
                            }
                            initial.insert(p.name.clone(), value);
                        }
                        tasks.push(Task::Iterate(
                            instruction,
                            Rc::new(items),
                            0,
                            initial,
                            Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel,
                                rule,
                            },
                        ));
                    }
                    Instruction::NextIteration(supplied) => {
                        let Some(state) = iterations.last_mut() else {
                            return Err(Diagnostic::new(
                                "XTSE3120",
                                "xsl:next-iteration outside xsl:iterate",
                                "run",
                            ));
                        };
                        let mut next = Variables::new();
                        for declared in state.parameters {
                            next.insert(
                                declared.name.clone(),
                                env.get(&declared.name).cloned().unwrap_or_default(),
                            );
                        }
                        for p in supplied {
                            let BindingValue::Select(e) = &p.value else {
                                unreachable!()
                            };
                            let mut value =
                                xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                            if let Some(declared) =
                                state.parameters.iter().find(|d| d.name == p.name)
                            {
                                if let Some(ty) = &declared.ty {
                                    value = ty.convert(value, "XTTE0570")?;
                                }
                            } else {
                                return Err(Diagnostic::new(
                                    "XTSE3130",
                                    format!("unknown iteration parameter: {}", p.name),
                                    "run",
                                ));
                            }
                            next.insert(p.name.clone(), value);
                        }
                        state.next = Some(next);
                    }
                    Instruction::Break(content) => {
                        if let Some(state) = iterations.last_mut() {
                            state.broken = true;
                        }
                        tasks.push(Task::Body(
                            content,
                            0,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel,
                                rule,
                            },
                        ));
                    }
                    Instruction::AnalyzeString {
                        select,
                        regex,
                        flags,
                        matching,
                        non_matching,
                    } => {
                        let value = xpath::eval(select, &focus, &env, budget, 0, sheet.backwards)?;
                        // The select is converted as an argument of type xs:string?.
                        let input = match value.as_slice() {
                            [] => String::new(),
                            [item] => match xpath::atomize(item) {
                                Item::String(text)
                                | Item::Untyped(text)
                                | Item::AnyUri(text)
                                | Item::DerivedString(_, text) => text,
                                _ => {
                                    return Err(Diagnostic::new(
                                        "XPTY0004",
                                        "xsl:analyze-string requires a string",
                                        "run",
                                    ));
                                }
                            },
                            _ => {
                                return Err(Diagnostic::new(
                                    "XPTY0004",
                                    "xsl:analyze-string requires a single string",
                                    "run",
                                ));
                            }
                        };
                        let pattern = parts(regex, &focus, &env, budget, sheet.backwards)?;
                        let flags = parts(flags, &focus, &env, budget, sheet.backwards)?;
                        let segments =
                            crate::regex_functions::analyze(&input, &pattern, &flags, budget)
                                .map_err(|mut error| {
                                    // The instruction has its own codes for bad patterns and flags.
                                    match error.code.as_str() {
                                        "FORX0002" => error.code = "XTDE1140".into(),
                                        "FORX0001" => error.code = "XTDE1145".into(),
                                        _ => {}
                                    }
                                    error
                                })?;
                        let total = segments.len();
                        tasks.push(Task::SetAnalyzeGroups(xpath::analyze_groups()));
                        for (index, segment) in segments.into_iter().enumerate().rev() {
                            let (body, text, groups) = match segment {
                                crate::regex_functions::Segment::Match(groups) => {
                                    (matching, groups[0].clone(), groups)
                                }
                                crate::regex_functions::Segment::NonMatch(text) => {
                                    (non_matching, text, vec![])
                                }
                            };
                            let mut inner = (*env).clone();
                            let group_text: Vec<String> = groups.clone();
                            inner.insert(
                                xpath::REGEX_GROUPS.into(),
                                groups.into_iter().map(Item::String).collect(),
                            );
                            tasks.push(Task::Body(
                                body,
                                0,
                                Frame {
                                    // The segments form the sequence the instruction iterates.
                                    focus: Focus {
                                        item: Item::String(text),
                                        position: index + 1,
                                        size: total,
                                    },
                                    env: Rc::new(inner),
                                    depth: depth + 1,
                                    mode: mode.clone(),
                                    tunnel: tunnel.clone(),
                                    rule: None,
                                },
                            ));
                            tasks.push(Task::SetAnalyzeGroups(Some(group_text)));
                        }
                    }
                    Instruction::UseSets(names) => {
                        fn expand<'s>(
                            sheet: &'s Stylesheet,
                            name: &str,
                            out: &mut Vec<&'s [Instruction]>,
                        ) {
                            if let Some(set) = sheet.attribute_sets.get(name) {
                                for used in &set.uses {
                                    expand(sheet, used, out);
                                }
                                out.push(&set.body);
                            }
                        }
                        let mut bodies = vec![];
                        for name in names {
                            expand(sheet, name, &mut bodies);
                        }
                        let mut set_env = (*globals).clone();
                        for name in [
                            xpath::CURRENT_ITEM,
                            xpath::CURRENT_GROUP,
                            xpath::CURRENT_KEY,
                            xpath::REGEX_GROUPS,
                        ] {
                            if let Some(value) = env.get(name) {
                                set_env.insert(name.into(), value.clone());
                            }
                        }
                        let set_env = Rc::new(set_env);
                        for set_body in bodies.into_iter().rev() {
                            tasks.push(Task::Body(
                                set_body,
                                0,
                                Frame {
                                    focus: focus.clone(),
                                    env: set_env.clone(),
                                    depth: depth + 1,
                                    mode: mode.clone(),
                                    tunnel: tunnel.clone(),
                                    rule,
                                },
                            ));
                        }
                    }
                    Instruction::LiteralAttributes(attributes) => {
                        for (name, parts) in attributes {
                            let mut value = String::new();
                            for part in parts {
                                let mut v =
                                    xpath::eval(part, &focus, &env, budget, 0, sheet.backwards)?;
                                if sheet.backwards {
                                    v.truncate(1);
                                }
                                value.push_str(&xpath::simple_string(
                                    &v,
                                    " ",
                                    usize::MAX,
                                    sheet.backwards,
                                )?);
                            }
                            output.attribute(alias_literal_name(name, sheet), value)?;
                        }
                    }
                    Instruction::ForEachGroup(e, grouping, sorts, body) => {
                        let value = xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)?;
                        let groups = form_groups(value, grouping, &env, budget, sheet.backwards)?;
                        let mut scopes = vec![];
                        for (key, members) in &groups {
                            let mut inner = (*env).clone();
                            inner.insert(xpath::CURRENT_GROUP.into(), members.clone());
                            match key {
                                Some(key) => inner.insert(xpath::CURRENT_KEY.into(), key.clone()),
                                None => inner.remove(xpath::CURRENT_KEY),
                            };
                            scopes.push(inner);
                        }
                        let order = if sorts.is_empty() {
                            (0..groups.len()).collect()
                        } else {
                            let firsts =
                                groups.iter().map(|(_, m)| m[0].clone()).collect::<Vec<_>>();
                            crate::sort::order(
                                &firsts,
                                sorts,
                                &env,
                                &focus,
                                Some(&scopes),
                                budget,
                                sheet.backwards,
                            )?
                        };
                        let size = groups.len();
                        let mut scopes: Vec<_> = scopes.into_iter().map(Some).collect();
                        let mut groups: Vec<_> = groups.into_iter().map(Some).collect();
                        for (index, source) in order.into_iter().enumerate().rev() {
                            let (_, members) = groups[source].take().unwrap();
                            let inner = scopes[source].take().unwrap();
                            let first = members[0].clone();
                            tasks.push(Task::Body(
                                body,
                                0,
                                Frame {
                                    focus: Focus {
                                        item: first,
                                        position: index + 1,
                                        size,
                                    },
                                    env: Rc::new(inner),
                                    depth: depth + 1,
                                    mode: mode.clone(),
                                    tunnel: tunnel.clone(),
                                    rule: None,
                                },
                            ));
                        }
                    }
                    Instruction::If(e, body) => {
                        if xpath::boolean(&xpath::eval(
                            e,
                            &focus,
                            &env,
                            budget,
                            0,
                            sheet.backwards,
                        )?)? {
                            tasks.push(Task::Body(
                                body,
                                0,
                                Frame {
                                    focus,
                                    env,
                                    depth: depth + 1,
                                    mode,
                                    tunnel: tunnel.clone(),
                                    rule,
                                },
                            ));
                        }
                    }
                    Instruction::Unescaped(inner) => {
                        let previous = output.set_unescaped(true);
                        tasks.push(Task::Escaping(previous));
                        tasks.push(Task::Body(
                            inner,
                            0,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                        ));
                    }
                    Instruction::Choose(branches) => {
                        for (test, body) in branches {
                            if test
                                .as_ref()
                                .map(|e| {
                                    xpath::eval(e, &focus, &env, budget, 0, sheet.backwards)
                                        .and_then(|v| xpath::boolean(&v))
                                })
                                .transpose()?
                                .unwrap_or(true)
                            {
                                tasks.push(Task::Body(
                                    body,
                                    0,
                                    Frame {
                                        focus,
                                        env,
                                        depth: depth + 1,
                                        mode,
                                        tunnel: tunnel.clone(),
                                        rule,
                                    },
                                ));
                                break;
                            }
                        }
                    }
                    Instruction::NextMatch(params) => {
                        let before = rule.ok_or_else(|| {
                            Diagnostic::new(
                                "XTDE0560",
                                "next-match requires a current template rule",
                                "run",
                            )
                        })?;
                        tasks.push(Task::ApplyArguments(
                            vec![focus.clone()],
                            mode.clone(),
                            params,
                            0,
                            Supplied::inherited(tunnel.clone()),
                            Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel,
                                rule,
                            },
                            Some(before),
                        ));
                    }
                    Instruction::ApplyImports(params) => {
                        let current = rule.ok_or_else(|| {
                            Diagnostic::new(
                                "XTDE0560",
                                "apply-imports requires a current template rule",
                                "run",
                            )
                        })?;
                        // Only rules of lower import precedence are candidates.
                        let before = Rule {
                            precedence: current.precedence,
                            template: 0,
                            branch: 0,
                            priority: f64::NEG_INFINITY,
                        };
                        tasks.push(Task::ApplyArguments(
                            vec![focus.clone()],
                            mode.clone(),
                            params,
                            0,
                            Supplied::inherited(tunnel.clone()),
                            Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel,
                                rule,
                            },
                            Some(before),
                        ));
                    }
                    Instruction::Call(name, params) => {
                        let t = sheet
                            .templates
                            .iter()
                            .find(|t| t.name.as_ref() == Some(name))
                            .ok_or_else(|| {
                                Diagnostic::new(
                                    "XTSE0650",
                                    format!("unknown named template: {name}"),
                                    "run",
                                )
                            })?;
                        if t.visibility == "abstract" {
                            return Err(Diagnostic::new(
                                "XTDE3052",
                                format!("the abstract template {name} was not overridden"),
                                "run",
                            ));
                        }
                        tasks.push(Task::Arguments(
                            t,
                            params,
                            0,
                            Supplied::inherited(tunnel.clone()),
                            Frame {
                                focus,
                                env,
                                depth,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                        ));
                    }
                    Instruction::Element {
                        element,
                        in_scope_namespaces,
                        attributes,
                        body,
                    } => {
                        let mut element = element.clone();
                        element.name = alias_literal_name(&element.name, sheet);
                        element.namespaces.retain(|_, uri| {
                            !sheet.namespace_aliases.contains_key(uri)
                                || sheet
                                    .namespace_aliases
                                    .values()
                                    .any(|alias| alias.target == *uri)
                        });
                        for (prefix, uri) in in_scope_namespaces {
                            if sheet
                                .namespace_aliases
                                .values()
                                .any(|alias| alias.target == *uri)
                            {
                                element.namespaces.insert(prefix.clone(), uri.clone());
                            }
                        }
                        for (name, parts) in attributes {
                            let mut value = String::new();
                            for part in parts {
                                let mut v =
                                    xpath::eval(part, &focus, &env, budget, 0, sheet.backwards)?;
                                if sheet.backwards {
                                    v.truncate(1);
                                }
                                value.push_str(&xpath::simple_string(
                                    &v,
                                    " ",
                                    usize::MAX,
                                    sheet.backwards,
                                )?);
                            }
                            element
                                .attributes
                                .push((alias_literal_name(name, sheet), value));
                        }
                        if raw_active(&captures) {
                            begin_raw_node(&mut output, &mut captures, &mut tasks, depth, false);
                        }
                        output.start(element)?;
                        tasks.push(Task::Close);
                        tasks.push(Task::Body(
                            body,
                            0,
                            Frame {
                                focus,
                                env,
                                depth: depth + 1,
                                mode,
                                tunnel: tunnel.clone(),
                                rule,
                            },
                        ));
                    }
                }
            }
            Task::RawCopy(item, depth, namespaces) => match item {
                Item::Node(node) => {
                    if node.is_text() {
                        captures.last_mut().unwrap().items.extend(raw_text(
                            &node.string(),
                            trees,
                            limits.max_output_bytes,
                        )?);
                        continue;
                    }
                    if node.attribute.is_some() {
                        begin_raw_attribute(&mut output, &mut captures, &mut tasks, depth)?;
                        copied_leaf(node, &mut output)?;
                        continue;
                    }
                    begin_raw_node(
                        &mut output,
                        &mut captures,
                        &mut tasks,
                        depth,
                        node.is_document(),
                    );
                    tasks.push(Task::DeepCopy(node, depth, namespaces));
                }
                atomic => emit_value(vec![atomic], &mut tasks, depth, namespaces),
            },
            Task::DeepCopy(node, depth, namespaces) => {
                if output.simple_node(node)? {
                    continue;
                }
                if depth > limits.max_depth {
                    return Err(limit());
                }
                if node.is_document() || node.is_element() {
                    if node.is_element() {
                        let mut element = result::source_element(node.raw, true);
                        if !namespaces {
                            element.namespaces.clear();
                        }
                        output.start(element)?;
                        tasks.push(Task::Close);
                    }
                    for child in node.children().rev() {
                        tasks.push(Task::DeepCopy(child, depth + 1, namespaces));
                    }
                } else {
                    copied_leaf(node, &mut output)?;
                }
            }
            Task::FinishDocument(saved, depth) => {
                let xml = std::mem::replace(&mut output, saved).value;
                let value = trees.construct(xml, None, "XTTE0570")?;
                let Item::Node(node) = value.into_iter().next().unwrap() else {
                    unreachable!()
                };
                tasks.push(Task::DeepCopy(node, depth + 1, true));
            }
            Task::Value(item, depth, namespaces) => {
                if raw_active(&captures) {
                    captures.last_mut().unwrap().items.push(item);
                } else {
                    match item {
                        Item::Node(n) => tasks.push(Task::DeepCopy(n, depth + 1, namespaces)),
                        Item::Array(members) => {
                            if depth > limits.max_depth {
                                return Err(limit());
                            }
                            emit_value(
                                members.iter().flatten().cloned().collect(),
                                &mut tasks,
                                depth + 1,
                                namespaces,
                            );
                        }
                        Item::Map(_) | Item::Function(_) => {
                            // At the top of the principal result the item reaches the
                            // serializer, which cannot write it.
                            let code = if output.at_top_level() && !output.is_temporary() {
                                "SENR0001"
                            } else {
                                "XTDE0450"
                            };
                            return Err(Diagnostic::new(
                                code,
                                "a function item cannot be added to a constructed tree",
                                "run",
                            ));
                        }
                        atomic => output.atomic(&atomic.string_compat(sheet.backwards))?,
                    }
                }
            }
            Task::FinishCapture(kind, saved) => {
                let value = std::mem::replace(&mut output, saved).finish_simple()?;
                finish_capture(kind, value, &mut output, budget)?;
            }
            Task::RestoreRaw(was_raw) => restore_raw(&mut captures, was_raw),
            Task::SetAnalyzeGroups(groups) => {
                xpath::set_analyze_groups(groups);
            }
            Task::Escaping(previous) => {
                output.set_unescaped(previous);
            }
            Task::Close => output.end()?,
            Task::Iterate(instruction, items, index, params, frame) => {
                let Instruction::Iterate {
                    params: declared,
                    on_completion,
                    body,
                    ..
                } = instruction
                else {
                    unreachable!()
                };
                let mut env = (*frame.env).clone();
                env.extend(params.iter().map(|(k, v)| (k.clone(), v.clone())));
                if index == items.len() {
                    tasks.push(Task::Body(
                        on_completion,
                        0,
                        Frame {
                            focus: Focus {
                                item: Item::Absent,
                                position: 0,
                                size: 0,
                            },
                            env: Rc::new(env),
                            depth: frame.depth + 1,
                            mode: frame.mode.clone(),
                            tunnel: frame.tunnel.clone(),
                            rule: None,
                        },
                    ));
                    continue;
                }
                budget.tick()?;
                iterations.push(IterationState {
                    parameters: declared,
                    next: None,
                    broken: false,
                });
                tasks.push(Task::IterateNext(
                    instruction,
                    items.clone(),
                    index,
                    params,
                    frame.clone(),
                ));
                tasks.push(Task::Body(
                    body,
                    0,
                    Frame {
                        focus: Focus {
                            item: items[index].clone(),
                            position: index + 1,
                            size: items.len(),
                        },
                        env: Rc::new(env),
                        depth: frame.depth + 1,
                        mode: frame.mode.clone(),
                        tunnel: frame.tunnel.clone(),
                        rule: None,
                    },
                ));
            }
            Task::IterateNext(instruction, items, index, params, frame) => {
                let state = iterations.pop().expect("iteration state");
                if !state.broken {
                    tasks.push(Task::Iterate(
                        instruction,
                        items,
                        index + 1,
                        state.next.unwrap_or(params),
                        frame,
                    ));
                }
            }
        }
    }
    if let Some(result) = raw_result {
        let capture = captures.pop().unwrap();
        *result = capture.items;
        if let Some(markers) = markers {
            *markers = capture.conditional;
        }
    }
    Ok(output.value)
}

fn alias_literal_name(name: &crate::result::Name, sheet: &Stylesheet) -> crate::result::Name {
    let Some(alias) = sheet
        .namespace_aliases
        .get(name.uri.as_deref().unwrap_or(""))
    else {
        return name.clone();
    };
    crate::result::Name {
        local: name.local.clone(),
        qname: if alias.prefix.is_empty() {
            name.local.clone()
        } else {
            format!("{}:{}", alias.prefix, name.local)
        },
        uri: if alias.target.is_empty() {
            None
        } else {
            Some(alias.target.clone())
        },
    }
}
