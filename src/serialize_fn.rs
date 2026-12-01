//! `fn:serialize`: the xml, text and json output methods applied to an XDM sequence.
use crate::{
    Diagnostic,
    xpath::{Item, Value},
};

fn error(code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, message, "run")
}

fn method(params: Option<&Value<'_>>) -> Result<String, Diagnostic> {
    let Some(params) = params else {
        return Ok("xml".into());
    };
    let name = match params.as_slice() {
        [] => None,
        [Item::Map(map)] => match map.get(&Item::String("method".into())).map(Vec::as_slice) {
            None => None,
            Some([Item::String(s) | Item::Untyped(s)]) => Some(s.trim().to_owned()),
            Some(_) => {
                return Err(error("XPTY0004", "the method parameter must be a string"));
            }
        },
        // An `output:serialization-parameters` element: <output:method value="..."/>.
        [Item::Node(element)] if element.is_element() => element
            .children()
            .find(|c| c.is_element() && c.name().1 == "method")
            .and_then(|c| {
                c.attributes()
                    .into_iter()
                    .find(|a| a.name().1 == "value")
                    .map(|a| a.string().trim().to_owned())
            }),
        _ => {
            return Err(error(
                "XPTY0004",
                "serialization parameters must be a map or an element",
            ));
        }
    };
    let name = name.unwrap_or_else(|| "xml".into());
    match name.as_str() {
        "xml" | "xhtml" | "html" | "text" | "json" | "adaptive" => Ok(name),
        _ => Err(error(
            "SEPM0016",
            format!("unsupported output method {name}"),
        )),
    }
}

fn escape_text(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
}

fn atomic_string(item: &Item<'_>) -> Result<String, Diagnostic> {
    match item {
        Item::Node(node) => Ok(node.string()),
        Item::Map(_) | Item::Array(_) | Item::Function(_) => Err(error(
            "SENR0001",
            "maps, arrays and functions cannot be serialized with this method",
        )),
        other => Ok(crate::xpath::atomize(other).string()),
    }
}

fn json_value(value: &Value<'_>, out: &mut String, depth: usize) -> Result<(), Diagnostic> {
    if depth > 128 {
        return Err(error("SERE0023", "JSON value is nested too deeply"));
    }
    match value.as_slice() {
        [] => out.push_str("null"),
        [item] => json_item(item, out, depth)?,
        _ => {
            return Err(error(
                "SERE0023",
                "a JSON value cannot be a sequence of several items",
            ));
        }
    }
    Ok(())
}

fn json_item(item: &Item<'_>, out: &mut String, depth: usize) -> Result<(), Diagnostic> {
    match item {
        Item::Map(map) => {
            out.push('{');
            for (index, (key, value)) in map.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push('"');
                crate::json::json_escape(&atomic_string(key)?, out, false);
                out.push_str("\":");
                json_value(value, out, depth + 1)?;
            }
            out.push('}');
        }
        Item::Array(members) => {
            out.push('[');
            for (index, member) in members.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                json_value(member, out, depth + 1)?;
            }
            out.push(']');
        }
        Item::Boolean(b) => out.push_str(if *b { "true" } else { "false" }),
        Item::Number(n) => {
            if n.double().is_finite() {
                out.push_str(&n.string());
            } else {
                return Err(error(
                    "SERE0020",
                    "NaN and infinity cannot be serialized as JSON",
                ));
            }
        }
        Item::Function(_) => {
            return Err(error("SERE0021", "functions cannot be serialized as JSON"));
        }
        other => {
            out.push('"');
            crate::json::json_escape(&atomic_string(other)?, out, false);
            out.push('"');
        }
    }
    Ok(())
}

/// Serialize `items` with the method named in `params` (a map or serialization-parameters element).
pub(crate) fn serialize(
    items: &Value<'_>,
    params: Option<&Value<'_>>,
) -> Result<String, Diagnostic> {
    let method = method(params)?;
    let mut out = String::new();
    match method.as_str() {
        "json" => match items.as_slice() {
            [] => {}
            [item] => json_item(item, &mut out, 0)?,
            _ => {
                return Err(error("SERE0023", "the json method requires a single item"));
            }
        },
        "text" => {
            let parts = items
                .iter()
                .map(atomic_string)
                .collect::<Result<Vec<_>, _>>()?;
            out = parts.join(" ");
        }
        _ => {
            let mut previous_atomic = false;
            for item in items {
                match item {
                    Item::Node(node) => {
                        if node.is_attribute() || node.is_namespace() {
                            return Err(error(
                                "SENR0001",
                                "attribute and namespace nodes cannot be serialized",
                            ));
                        }
                        crate::node_copy::write(*node, &mut out);
                        previous_atomic = false;
                    }
                    other => {
                        if previous_atomic {
                            out.push(' ');
                        }
                        escape_text(&atomic_string(other)?, &mut out);
                        previous_atomic = true;
                    }
                }
            }
        }
    }
    Ok(out)
}
