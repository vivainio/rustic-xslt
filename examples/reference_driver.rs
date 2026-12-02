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
/// Compare dotted numeric versions component by component, padding with zeros.
fn compare_versions(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    (0..a.len().max(b.len()))
        .map(|i| {
            a.get(i)
                .copied()
                .unwrap_or(0)
                .cmp(&b.get(i).copied().unwrap_or(0))
        })
        .find(|o| o.is_ne())
        .unwrap_or(std::cmp::Ordering::Equal)
}
fn version_parts(version: &str) -> Vec<u64> {
    version
        .split(['.', '-'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}
/// Does `version` satisfy a package-version spec: `*`, `1.*`, `1.2.3` or `1.2+`?
fn version_matches(spec: &str, version: &str) -> bool {
    // A range is a comma-separated list; `A to B` is an inclusive interval.
    if spec.contains(',') {
        return spec.split(',').any(|item| version_matches(item, version));
    }
    if let Some((low, high)) = spec.split_once(" to ") {
        let actual = version_parts(version);
        return compare_versions(&actual, &version_parts(low.trim())).is_ge()
            && compare_versions(&actual, &version_parts(high.trim())).is_le();
    }
    let spec = spec.trim();
    if spec == "*" {
        return true;
    }
    if let Some(minimum) = spec.strip_suffix('+') {
        return compare_versions(&version_parts(version), &version_parts(minimum)).is_ge();
    }
    let actual = version_parts(version);
    let wanted: Vec<&str> = spec.split('.').collect();
    wanted.iter().enumerate().all(|(i, part)| {
        *part == "*" || part.parse::<u64>().ok() == Some(actual.get(i).copied().unwrap_or(0))
    }) && (wanted.last() == Some(&"*")
        || wanted.len() >= actual.len()
        || actual[wanted.len()..].iter().all(|n| *n == 0))
}
/// Find the highest-versioned package whose name and version match a `package:NAME@SPEC` key.
fn find_package(packages: &[(String, String, String)], key: &str) -> Option<String> {
    let (name, spec) = key.strip_prefix("package:")?.rsplit_once('@')?;
    packages
        .iter()
        .filter(|(n, v, _)| n == name && version_matches(spec, v))
        .max_by(|a, b| compare_versions(&version_parts(&a.1), &version_parts(&b.1)))
        .map(|(_, _, text)| text.clone())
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
    let packages: std::sync::Arc<Vec<(String, String, String)>> = std::sync::Arc::new(
        req.get("packages")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|p| {
                        Some((
                            p.get("name")?.as_str()?.to_owned(),
                            p.get("version")?.as_str()?.to_owned(),
                            p.get("text")?.as_str()?.to_owned(),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    );
    let resolve = |href: &str| {
        if let Some(text) = find_package(&packages, href) {
            return Ok(text);
        }
        resources.get(href).cloned().ok_or_else(|| Diagnostic {
            code: "XTSE0165".into(),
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
            // Always supply the resolver, so a missing module is XTSE0165 and not "unsupported".
            Stylesheet::compile_with_base_uri_and_resolver(string("stylesheet"), uri, &resolve)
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
        initial_match_selection: req
            .get("initialMatchSelection")
            .and_then(Value::as_str)
            .map(str::to_owned),
        initial_function: req.get("initialFunction").and_then(|f| {
            let name = f.get("name")?.as_str()?.to_owned();
            let args = f
                .get("arguments")?
                .as_array()?
                .iter()
                .filter_map(|a| a.as_str().map(str::to_owned))
                .collect();
            Some((name, args))
        }),
        initial_function_check: req
            .get("initialFunctionCheck")
            .and_then(Value::as_str)
            .map(str::to_owned),
        collections: req
            .get("collections")
            .and_then(Value::as_object)
            .map(|collections| {
                collections
                    .iter()
                    .map(|(uri, members)| {
                        (
                            uri.clone(),
                            members
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|m| m.as_str().map(str::to_owned))
                                .collect(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default(),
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
