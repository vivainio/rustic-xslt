//! Development-only JSON-lines protocol used by the W3C/differential harness.
use rust_xslt::{Diagnostic, ParameterValue, Stylesheet, TransformOptions};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
fn diagnostic(e: Diagnostic) -> Value {
    json!({ "code": e.code, "message": e.message, "phase": e.phase, "line": e.line, "col": e.column })
}
fn parameter(value: &Value) -> Result<ParameterValue, Diagnostic> {
    let invalid = || Diagnostic {
        code: "RUST_XSLT_INVALID_PARAMETER".into(),
        message: "invalid driver parameter value".into(),
        phase: "run",
        line: 0,
        column: 0,
    };
    if let Some(s) = value.as_str() {
        return Ok(ParameterValue::String(s.into()));
    }
    if let Some(b) = value.as_bool() {
        return Ok(ParameterValue::Boolean(b));
    }
    let text = value.get("value").and_then(Value::as_str);
    Ok(match value.get("type").and_then(Value::as_str) {
        Some("empty") => ParameterValue::Empty,
        Some("integer") => ParameterValue::Integer(text.ok_or_else(invalid)?.into()),
        Some("decimal") => ParameterValue::Decimal(text.ok_or_else(invalid)?.into()),
        Some("untypedAtomic") => ParameterValue::UntypedAtomic(text.ok_or_else(invalid)?.into()),
        Some("double" | "float") => {
            let s = text.ok_or_else(invalid)?;
            let n = match s {
                "INF" => f64::INFINITY,
                "-INF" => f64::NEG_INFINITY,
                "NaN" => f64::NAN,
                _ => s.parse().map_err(|_| invalid())?,
            };
            if value["type"] == "float" {
                ParameterValue::Float(n as f32)
            } else {
                ParameterValue::Double(n)
            }
        }
        _ => return Err(invalid()),
    })
}
/// Read a `file:` URI only if it resolves to a file inside `root`.
fn confined_file(root: Option<&std::path::Path>, href: &str) -> Option<String> {
    let root = root?;
    let path = href.strip_prefix("file://")?;
    if path.contains(['?', '#']) {
        return None;
    }
    let mut bytes = Vec::new();
    let mut input = path.bytes();
    while let Some(b) = input.next() {
        if b == b'%' {
            let hi = (input.next()? as char).to_digit(16)?;
            let lo = (input.next()? as char).to_digit(16)?;
            bytes.push((hi * 16 + lo) as u8);
        } else {
            bytes.push(b);
        }
    }
    let resolved = std::fs::canonicalize(String::from_utf8(bytes).ok()?).ok()?;
    resolved
        .starts_with(root)
        .then(|| std::fs::read_to_string(resolved).ok())
        .flatten()
}
fn run(req: Value) -> Value {
    let string = |key| req.get(key).and_then(Value::as_str).unwrap_or("");
    let resources: std::sync::Arc<std::collections::BTreeMap<String, String>> = std::sync::Arc::new(
        req.get("resources")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                    .collect()
            })
            .unwrap_or_default(),
    );
    let resolve = |href: &str| {
        resources.get(href).cloned().ok_or_else(|| Diagnostic {
            code: "RUST_XSLT_UNSUPPORTED".into(),
            message: format!("stylesheet module not mapped: {href}"),
            phase: "compile",
            line: 0,
            column: 0,
        })
    };
    let mut statics = std::collections::BTreeMap::new();
    if let Some(params) = req.get("staticParams").and_then(Value::as_object) {
        for (k, v) in params {
            match parameter(v) {
                Ok(value) => {
                    statics.insert(k.clone(), value);
                }
                Err(e) => return json!({"diagnostics":[diagnostic(e)]}),
            }
        }
    }
    let compile = || {
        if req
            .get("xpathOnly")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            #[cfg(feature = "conformance")]
            {
                Stylesheet::compile_xpath_test_stylesheet(string("stylesheet"))
            }
            #[cfg(not(feature = "conformance"))]
            {
                Err(rust_xslt::Diagnostic {
                    code: "RUST_XSLT_UNSUPPORTED".into(),
                    message: "XPath test profile requires the conformance feature".into(),
                    phase: "compile",
                    line: 0,
                    column: 0,
                })
            }
        } else if let Some(uri) = req.get("stylesheetURI").and_then(Value::as_str) {
            if resources.is_empty() {
                Stylesheet::compile_with_base_uri(string("stylesheet"), uri)
            } else {
                Stylesheet::compile_with_base_uri_and_resolver(string("stylesheet"), uri, &resolve)
            }
        } else if resources.is_empty() {
            Stylesheet::compile(string("stylesheet"))
        } else {
            Stylesheet::compile_with_resolver(string("stylesheet"), &resolve)
        }
    };
    let compiled = match Stylesheet::with_static_parameters(&statics, compile) {
        Ok(result) => result,
        Err(e) => return json!({"diagnostics":[diagnostic(e)]}),
    };
    let sheet = match compiled {
        Ok(s) => s,
        Err(e) => return json!({"diagnostics":[diagnostic(e)]}),
    };
    if string("operation") == "compile" {
        return json!({"diagnostics":[]});
    }
    // Development-only: allow reading files below one directory (the suite checkout).
    let root = req
        .get("resourceRoot")
        .and_then(Value::as_str)
        .and_then(|r| std::fs::canonicalize(r).ok());
    let mut options = TransformOptions {
        resolver: Some(rust_xslt::ResourceResolver::new(move |href| {
            if let Some(text) = resources.get(href) {
                return Ok(text.clone());
            }
            confined_file(root.as_deref(), href).ok_or_else(|| Diagnostic {
                code: "FODC0002".into(),
                message: format!("resource not found: {href}"),
                phase: "run",
                line: 0,
                column: 0,
            })
        })),
        initial_template: req
            .get("initialTemplate")
            .and_then(Value::as_str)
            .map(str::to_owned),
        initial_mode: req
            .get("initialMode")
            .and_then(Value::as_str)
            .map(str::to_owned),
        source_uri: req
            .get("sourceURI")
            .and_then(Value::as_str)
            .map(str::to_owned),
        limits: rust_xslt::Limits {
            max_steps: req
                .get("maxSteps")
                .and_then(Value::as_u64)
                .unwrap_or(1_000_000),
            ..Default::default()
        },
        ..Default::default()
    };
    for (key, kind) in [
        ("params", 0),
        ("initialParams", 1),
        ("initialTunnelParams", 2),
    ] {
        if let Some(params) = req.get(key).and_then(Value::as_object) {
            for (k, v) in params {
                let value = match parameter(v) {
                    Ok(value) => value,
                    Err(e) => return json!({"diagnostics":[diagnostic(e)]}),
                };
                match kind {
                    1 => {
                        options.initial_parameters.insert(k.clone(), value);
                    }
                    2 => {
                        options.initial_tunnel_parameters.insert(k.clone(), value);
                    }
                    _ => {
                        options.typed_parameters.insert(k.clone(), value);
                    }
                }
            }
        }
    }
    #[cfg(feature = "conformance")]
    let method = sheet.conformance_output_method().to_owned();
    #[cfg(not(feature = "conformance"))]
    let method = roxmltree::Document::parse(string("stylesheet"))
        .ok()
        .and_then(|d| {
            d.root_element()
                .children()
                .find(|n| {
                    n.is_element()
                        && n.tag_name().namespace() == Some("http://www.w3.org/1999/XSL/Transform")
                        && n.tag_name().name() == "output"
                        && n.attribute("name").is_none()
                })
                .and_then(|n| n.attribute("method"))
                .map(str::to_owned)
        })
        .unwrap_or("xml".into());
    match sheet.transform_with_documents(string("source"), &options) {
        Ok(result) => json!({"output":result.principal,"method":method,"diagnostics":[],
            "documents": result.documents.into_iter().map(|document| (document.href, document.content)).collect::<std::collections::BTreeMap<_, _>>(),
            "messages": result.messages}),
        Err(e) => json!({"diagnostics":[diagnostic(e)]}),
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let req: Value = serde_json::from_str(&line?)?;
        serde_json::to_writer(&mut stdout, &run(req))?;
        stdout.write_all(b"\n")?;
        stdout.flush()?;
    }
    Ok(())
}
