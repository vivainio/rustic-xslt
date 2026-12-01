//! `fn:transform`: run a nested transformation described by an options map. Supported options are
//! `stylesheet-location`, `stylesheet-node`, `stylesheet-text`, `source-node`, `static-params`,
//! `stylesheet-params`, `initial-template`, `initial-mode` and `delivery-format`
//! (`document`, the default, or `serialized`). The result map carries the principal `output`.
use crate::{
    Diagnostic, ParameterValue, Stylesheet, TransformOptions,
    number::Number,
    runtime::FunctionRuntime,
    xpath::{Item, MapValue, Value},
};
use std::{collections::BTreeMap, rc::Rc};

fn fail(code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, message, "run")
}

/// A parameter name as the API expects it: a local name or `Q{uri}local`.
fn parameter_name(key: &Item<'_>) -> Result<String, Diagnostic> {
    match key {
        Item::String(s) | Item::Untyped(s) => Ok(s.clone()),
        Item::QName(q) => Ok(match &q.uri {
            Some(uri) => format!("Q{{{uri}}}{}", q.local),
            None => q.local.clone(),
        }),
        _ => Err(fail(
            "XPTY0004",
            "parameter names must be strings or QNames",
        )),
    }
}

fn single_value(item: &Item<'_>) -> Result<ParameterValue, Diagnostic> {
    Ok(match item {
        Item::String(s) => ParameterValue::String(s.clone()),
        Item::Untyped(s) => ParameterValue::UntypedAtomic(s.clone()),
        Item::Boolean(b) => ParameterValue::Boolean(*b),
        Item::Number(Number::Integer(n) | Number::DerivedInteger(_, n)) => {
            ParameterValue::Integer(n.to_string())
        }
        Item::Number(number @ Number::Decimal(_)) => ParameterValue::Decimal(number.string()),
        Item::Number(Number::Double(d)) => ParameterValue::Double(*d),
        Item::Number(Number::Float(f)) => ParameterValue::Float(*f),
        Item::Node(node) => ParameterValue::UntypedAtomic(node.string()),
        _ => {
            return Err(fail(
                "FOXT0002",
                "only atomic values and nodes can be passed as transformation parameters",
            ));
        }
    })
}

fn parameter_value(value: &Value<'_>) -> Result<ParameterValue, Diagnostic> {
    Ok(match value.as_slice() {
        [] => ParameterValue::Empty,
        [item] => single_value(item)?,
        items => ParameterValue::Sequence(
            items
                .iter()
                .map(single_value)
                .collect::<Result<Vec<_>, _>>()?,
        ),
    })
}

fn parameters(
    options: &MapValue<'_>,
    key: &str,
) -> Result<BTreeMap<String, ParameterValue>, Diagnostic> {
    let mut out = BTreeMap::new();
    let Some(value) = options.get(&Item::String(key.into())) else {
        return Ok(out);
    };
    let [Item::Map(map)] = value.as_slice() else {
        return Err(fail("XPTY0004", format!("{key} must be a map")));
    };
    for (name, value) in map.iter() {
        out.insert(parameter_name(name)?, parameter_value(value)?);
    }
    Ok(out)
}

fn string_option(options: &MapValue<'_>, key: &str) -> Result<Option<String>, Diagnostic> {
    match options.get(&Item::String(key.into())).map(Vec::as_slice) {
        None | Some([]) => Ok(None),
        Some([Item::String(s) | Item::Untyped(s) | Item::AnyUri(s)]) => Ok(Some(s.clone())),
        Some(_) => Err(fail("XPTY0004", format!("{key} must be a string"))),
    }
}

fn node_text(options: &MapValue<'_>, key: &str) -> Result<Option<String>, Diagnostic> {
    match options.get(&Item::String(key.into())).map(Vec::as_slice) {
        None | Some([]) => Ok(None),
        Some([Item::Node(node)]) => {
            let mut text = String::new();
            crate::node_copy::write(*node, &mut text);
            Ok(Some(text))
        }
        Some(_) => Err(fail("XPTY0004", format!("{key} must be a single node"))),
    }
}

/// Run the transformation described by `options`. `base` is the static base URI for relative
/// stylesheet locations; `remaining` is the step budget left to the caller.
pub(crate) fn transform<'a>(
    options: &Value<'a>,
    runtime: &FunctionRuntime<'a>,
    base: Option<&str>,
    remaining: u64,
) -> Result<Value<'a>, Diagnostic> {
    let options = crate::maps::entries(options)?;
    let resolver = runtime
        .options
        .resolver
        .clone()
        .ok_or_else(|| fail("FOXT0002", "transform needs a resource resolver"))?;
    let (text, uri) = if let Some(location) = string_option(&options, "stylesheet-location")? {
        let uri = crate::uri_resolution::resolve(&location, base)
            .map_err(|_| fail("FOXT0002", "invalid stylesheet location"))?;
        let text = (resolver.0)(&uri)
            .map_err(|_| fail("FOXT0002", format!("cannot load the stylesheet {uri}")))?;
        (text, Some(uri))
    } else if let Some(text) = node_text(&options, "stylesheet-node")? {
        (text, None)
    } else if let Some(text) = string_option(&options, "stylesheet-text")? {
        (text, None)
    } else {
        return Err(fail("FOXT0002", "no stylesheet was supplied"));
    };
    let statics = parameters(&options, "static-params")?;
    let load = |href: &str| (resolver.0)(href);
    let compiled = Stylesheet::with_static_parameters(&statics, || match &uri {
        Some(uri) => Stylesheet::compile_with_base_uri_and_resolver(&text, uri, &load),
        None => Stylesheet::compile_with_resolver(&text, &load),
    })?
    .map_err(|e| fail("FOXT0003", format!("{}: {}", e.code, e.message)))?;
    let source = node_text(&options, "source-node")?;
    let initial_template = string_option(&options, "initial-template")?;
    if source.is_none() && initial_template.is_none() {
        return Err(fail(
            "FOXT0002",
            "a source-node or an initial-template is required",
        ));
    }
    let mut limits = runtime.options.limits;
    limits.max_steps = limits.max_steps.min(remaining);
    let nested = TransformOptions {
        typed_parameters: parameters(&options, "stylesheet-params")?,
        initial_template,
        initial_mode: string_option(&options, "initial-mode")?,
        source_uri: None,
        limits,
        resolver: Some(resolver.clone()),
        ..TransformOptions::default()
    };
    let output = compiled
        .transform_with_options(source.as_deref().unwrap_or("<_/>"), &nested)
        .map_err(|e| fail("FOXT0003", format!("{}: {}", e.code, e.message)))?;
    let delivered = match string_option(&options, "delivery-format")?.as_deref() {
        None | Some("document") => {
            // The serialized result may start with an XML declaration, which cannot be embedded.
            let body = match output.strip_prefix("<?xml") {
                Some(rest) => rest.split_once("?>").map_or(rest, |(_, tail)| tail),
                None => &output,
            };
            runtime
                .trees
                .construct(body.trim_start().to_owned(), None, "FOXT0003")
                .unwrap_or_else(|_| vec![Item::String(output.clone())])
        }
        Some("serialized") => vec![Item::String(output)],
        Some(other) => {
            return Err(fail(
                "FOXT0002",
                format!("unsupported delivery-format {other}"),
            ));
        }
    };
    let mut result = MapValue::default();
    result.insert(Item::String("output".into()), delivered);
    Ok(vec![Item::Map(Rc::new(result))])
}
