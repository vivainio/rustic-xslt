//! `fn:parse-json`: RFC 8259 text to maps, arrays, strings, doubles and booleans.
use crate::{
    Diagnostic,
    number::Number,
    xpath::{Item, MapValue, Value},
};
use std::rc::Rc;

fn invalid(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("FOJS0001", message, "run")
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Duplicates {
    UseFirst,
    UseLast,
    Reject,
    /// `json-to-xml` only: keep every duplicate entry.
    Retain,
}

pub(crate) const FN_NS: &str = "http://www.w3.org/2005/xpath-functions";

pub(crate) struct Options {
    pub duplicates: Duplicates,
    pub liberal: bool,
    /// Keep JSON escape sequences in strings instead of expanding them.
    pub escape: bool,
}

struct Parser<'t> {
    chars: Vec<char>,
    index: usize,
    options: &'t Options,
}

const MAX_DEPTH: usize = 128;

/// Characters outside the XML 1.0 `Char` production become U+FFFD.
fn xml_char(code: u32) -> char {
    match code {
        0x9 | 0xA | 0xD | 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF => {
            char::from_u32(code).unwrap_or('\u{FFFD}')
        }
        _ => '\u{FFFD}',
    }
}

impl<'t> Parser<'t> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.index).copied()
    }
    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.index += 1;
        }
    }
    fn expect(&mut self, c: char) -> Result<(), Diagnostic> {
        if self.peek() == Some(c) {
            self.index += 1;
            Ok(())
        } else {
            Err(invalid(format!("expected '{c}' in JSON text")))
        }
    }
    fn literal(&mut self, word: &str) -> Result<(), Diagnostic> {
        for c in word.chars() {
            self.expect(c)?;
        }
        Ok(())
    }
    fn value<'a>(&mut self, depth: usize) -> Result<Value<'a>, Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(invalid("JSON text is nested too deeply"));
        }
        self.skip_whitespace();
        match self.peek() {
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => Ok(vec![Item::String(self.string()?)]),
            Some('t') => {
                self.literal("true")?;
                Ok(vec![Item::Boolean(true)])
            }
            Some('f') => {
                self.literal("false")?;
                Ok(vec![Item::Boolean(false)])
            }
            Some('n') => {
                self.literal("null")?;
                Ok(vec![])
            }
            Some('-' | '0'..='9') => self.number(),
            _ => Err(invalid("unexpected character in JSON text")),
        }
    }
    fn number<'a>(&mut self) -> Result<Value<'a>, Diagnostic> {
        let text = self.number_text()?;
        let number: f64 = text.parse().map_err(|_| invalid("invalid JSON number"))?;
        Ok(vec![Item::Number(Number::Double(number))])
    }
    fn number_text(&mut self) -> Result<String, Diagnostic> {
        let start = self.index;
        if self.peek() == Some('-') {
            self.index += 1;
        }
        match self.peek() {
            Some('0') => self.index += 1,
            Some('1'..='9') => {
                while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.index += 1;
                }
            }
            _ => return Err(invalid("invalid JSON number")),
        }
        if self.peek() == Some('.') {
            self.index += 1;
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(invalid("invalid JSON number"));
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.index += 1;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.index += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.index += 1;
            }
            if !self.peek().is_some_and(|c| c.is_ascii_digit()) {
                return Err(invalid("invalid JSON number"));
            }
            while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                self.index += 1;
            }
        }
        Ok(self.chars[start..self.index].iter().collect())
    }
    fn hex4(&mut self) -> Result<u32, Diagnostic> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = self
                .peek()
                .and_then(|c| c.to_digit(16))
                .ok_or_else(|| invalid("invalid \\u escape in JSON string"))?;
            value = value * 16 + digit;
            self.index += 1;
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<String, Diagnostic> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let c = self
                .peek()
                .ok_or_else(|| invalid("unterminated JSON string"))?;
            self.index += 1;
            match c {
                '"' => return Ok(out),
                '\\' if self.options.escape => {
                    let escape = self
                        .peek()
                        .ok_or_else(|| invalid("unterminated JSON string"))?;
                    self.index += 1;
                    // Quotation mark and solidus never need to stay escaped in XML.
                    if matches!(escape, '"' | '/') {
                        out.push(escape);
                        continue;
                    }
                    out.push('\\');
                    out.push(escape);
                    match escape {
                        '\\' | 'b' | 'f' | 'n' | 'r' | 't' => {}
                        'u' => {
                            for _ in 0..4 {
                                let digit = self
                                    .peek()
                                    .filter(|c| c.is_ascii_hexdigit())
                                    .ok_or_else(|| invalid("invalid \\u escape in JSON string"))?;
                                out.push(digit);
                                self.index += 1;
                            }
                        }
                        _ if self.options.liberal => {}
                        _ => return Err(invalid("invalid escape in JSON string")),
                    }
                }
                '\\' => {
                    let escape = self
                        .peek()
                        .ok_or_else(|| invalid("unterminated JSON string"))?;
                    self.index += 1;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&first)
                                && self.peek() == Some('\\')
                                && self.chars.get(self.index + 1) == Some(&'u')
                            {
                                let saved = self.index;
                                self.index += 2;
                                match self.hex4() {
                                    Ok(second) if (0xDC00..0xE000).contains(&second) => {
                                        0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                                    }
                                    _ => {
                                        self.index = saved;
                                        first
                                    }
                                }
                            } else {
                                first
                            };
                            out.push(xml_char(code));
                        }
                        _ if self.options.liberal => out.push(escape),
                        _ => return Err(invalid("invalid escape in JSON string")),
                    }
                }
                c if (c as u32) < 0x20 && !self.options.liberal => {
                    return Err(invalid("control character in JSON string"));
                }
                c => out.push(if self.options.escape {
                    c
                } else {
                    xml_char(c as u32)
                }),
            }
        }
    }
    fn array<'a>(&mut self, depth: usize) -> Result<Value<'a>, Diagnostic> {
        self.expect('[')?;
        let mut members: Vec<Value<'a>> = vec![];
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.index += 1;
            return Ok(vec![Item::Array(Rc::new(members))]);
        }
        loop {
            members.push(self.value(depth + 1)?);
            self.skip_whitespace();
            match self.peek() {
                Some(',') => self.index += 1,
                Some(']') => {
                    self.index += 1;
                    return Ok(vec![Item::Array(Rc::new(members))]);
                }
                _ => return Err(invalid("expected ',' or ']' in JSON array")),
            }
        }
    }
    fn object<'a>(&mut self, depth: usize) -> Result<Value<'a>, Diagnostic> {
        self.expect('{')?;
        let mut map = MapValue::default();
        self.skip_whitespace();
        if self.peek() == Some('}') {
            self.index += 1;
            return Ok(vec![Item::Map(Rc::new(map))]);
        }
        loop {
            self.skip_whitespace();
            let key = Item::String(self.string()?);
            self.skip_whitespace();
            self.expect(':')?;
            let value = self.value(depth + 1)?;
            match (map.get(&key).is_some(), self.options.duplicates) {
                (true, Duplicates::Reject) => {
                    return Err(Diagnostic::new(
                        "FOJS0003",
                        "duplicate key in JSON object",
                        "run",
                    ));
                }
                (true, Duplicates::UseFirst) => {}
                _ => map.insert(key, value),
            }
            self.skip_whitespace();
            match self.peek() {
                Some(',') => self.index += 1,
                Some('}') => {
                    self.index += 1;
                    return Ok(vec![Item::Map(Rc::new(map))]);
                }
                _ => return Err(invalid("expected ',' or '}' in JSON object")),
            }
        }
    }
}

pub(crate) fn parse<'a>(text: &str, options: &Options) -> Result<Value<'a>, Diagnostic> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        index: 0,
        options,
    };
    let value = parser.value(0)?;
    parser.skip_whitespace();
    if parser.index != parser.chars.len() {
        return Err(invalid("unexpected content after the JSON value"));
    }
    Ok(value)
}

impl Options {
    /// Read the shared `liberal`, `escape` and `duplicates` options from an options map.
    /// `json-to-xml` also accepts `duplicates=retain`; `validate=true` needs schema support.
    pub(crate) fn from_map(
        supplied: &Value<'_>,
        xml: bool,
        default: Duplicates,
    ) -> Result<Self, Diagnostic> {
        let map = crate::maps::entries(supplied)?;
        let mut options = Options {
            duplicates: default,
            liberal: false,
            escape: false,
        };
        let boolean = |name: &str| -> Result<Option<bool>, Diagnostic> {
            match map.get(&Item::String(name.into())).map(Vec::as_slice) {
                None => Ok(None),
                Some([Item::Boolean(b)]) => Ok(Some(*b)),
                Some(_) => Err(Diagnostic::new(
                    "XPTY0004",
                    format!("the {name} option must be a boolean"),
                    "run",
                )),
            }
        };
        if let Some(fallback) = map.get(&Item::String("fallback".into()))
            && !matches!(fallback.as_slice(), [Item::Function(_)])
        {
            return Err(Diagnostic::new(
                "XPTY0004",
                "the fallback option must be a function",
                "run",
            ));
        }
        options.liberal = boolean("liberal")?.unwrap_or(false);
        options.escape = boolean("escape")?.unwrap_or(false);
        if xml && boolean("validate")? == Some(true) {
            return Err(Diagnostic::new(
                "FOJS0004",
                "schema validation is not supported",
                "run",
            ));
        }
        if let Some(v) = map.get(&Item::String("duplicates".into())) {
            options.duplicates = match v.as_slice() {
                [Item::String(s)] if s == "use-first" => Duplicates::UseFirst,
                [Item::String(s)] if s == "use-last" && !xml => Duplicates::UseLast,
                [Item::String(s)] if s == "reject" => Duplicates::Reject,
                [Item::String(s)] if s == "retain" && xml => Duplicates::Retain,
                [Item::String(_)] => {
                    return Err(Diagnostic::new(
                        "FOJS0005",
                        "invalid duplicates option",
                        "run",
                    ));
                }
                _ => {
                    return Err(Diagnostic::new(
                        "XPTY0004",
                        "the duplicates option must be a string",
                        "run",
                    ));
                }
            };
        }
        Ok(options)
    }
}

fn escape_text(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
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
    out
}

impl<'t> Parser<'t> {
    fn open(&self, name: &str, key: Option<&str>, extra: &str, root: bool) -> String {
        let mut tag = format!("<{name}");
        if root {
            tag.push_str(&format!(" xmlns=\"{FN_NS}\""));
        }
        if let Some(key) = key {
            tag.push_str(&format!(" key=\"{}\"", escape_text(key, true)));
            if self.options.escape && key.contains('\\') {
                tag.push_str(" escaped-key=\"true\"");
            }
        }
        tag.push_str(extra);
        tag
    }
    /// Parse one JSON value into the `fn:json-to-xml` element form.
    fn xml_value(
        &mut self,
        depth: usize,
        key: Option<&str>,
        root: bool,
        out: &mut String,
    ) -> Result<(), Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(invalid("JSON text is nested too deeply"));
        }
        self.skip_whitespace();
        match self.peek() {
            Some('{') => {
                self.expect('{')?;
                out.push_str(&self.open("map", key, "", root));
                out.push('>');
                let mut seen = std::collections::HashSet::new();
                self.skip_whitespace();
                if self.peek() == Some('}') {
                    self.index += 1;
                } else {
                    loop {
                        self.skip_whitespace();
                        let name = self.string()?;
                        self.skip_whitespace();
                        self.expect(':')?;
                        let duplicate = !seen.insert(name.clone());
                        match (duplicate, self.options.duplicates) {
                            (true, Duplicates::Reject) => {
                                return Err(Diagnostic::new(
                                    "FOJS0003",
                                    "duplicate key in JSON object",
                                    "run",
                                ));
                            }
                            (true, Duplicates::Retain) | (false, _) => {
                                self.xml_value(depth + 1, Some(&name), false, out)?;
                            }
                            (true, _) => {
                                self.xml_value(depth + 1, Some(&name), false, &mut String::new())?
                            }
                        }
                        self.skip_whitespace();
                        match self.peek() {
                            Some(',') => self.index += 1,
                            Some('}') => {
                                self.index += 1;
                                break;
                            }
                            _ => return Err(invalid("expected ',' or '}' in JSON object")),
                        }
                    }
                }
                out.push_str("</map>");
            }
            Some('[') => {
                self.expect('[')?;
                out.push_str(&self.open("array", key, "", root));
                out.push('>');
                self.skip_whitespace();
                if self.peek() == Some(']') {
                    self.index += 1;
                } else {
                    loop {
                        self.xml_value(depth + 1, None, false, out)?;
                        self.skip_whitespace();
                        match self.peek() {
                            Some(',') => self.index += 1,
                            Some(']') => {
                                self.index += 1;
                                break;
                            }
                            _ => return Err(invalid("expected ',' or ']' in JSON array")),
                        }
                    }
                }
                out.push_str("</array>");
            }
            Some('"') => {
                let text = self.string()?;
                let escaped = if self.options.escape && text.contains('\\') {
                    " escaped=\"true\""
                } else {
                    ""
                };
                out.push_str(&self.open("string", key, escaped, root));
                out.push('>');
                out.push_str(&escape_text(&text, false));
                out.push_str("</string>");
            }
            Some('t') => {
                self.literal("true")?;
                out.push_str(&self.open("boolean", key, "", root));
                out.push_str(">true</boolean>");
            }
            Some('f') => {
                self.literal("false")?;
                out.push_str(&self.open("boolean", key, "", root));
                out.push_str(">false</boolean>");
            }
            Some('n') => {
                self.literal("null")?;
                out.push_str(&self.open("null", key, "", root));
                out.push_str("/>");
            }
            Some('-' | '0'..='9') => {
                let text = self.number_text()?;
                let number = Number::cast("double", &text)?.string();
                out.push_str(&self.open("number", key, "", root));
                out.push('>');
                out.push_str(&number);
                out.push_str("</number>");
            }
            _ => return Err(invalid("unexpected character in JSON text")),
        }
        Ok(())
    }
}

/// `fn:json-to-xml`: serialize the document element of the result tree.
pub(crate) fn to_xml(text: &str, options: &Options) -> Result<String, Diagnostic> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        index: 0,
        options,
    };
    let mut out = String::new();
    parser.xml_value(0, None, true, &mut out)?;
    parser.skip_whitespace();
    if parser.index != parser.chars.len() {
        return Err(invalid("unexpected content after the JSON value"));
    }
    Ok(out)
}

fn bad_xml(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new("FOJS0006", message, "run")
}

/// Encode text as a JSON string body. The solidus is always escaped, as `fn:xml-to-json` requires.
pub(crate) fn json_escape(text: &str, out: &mut String, solidus: bool) {
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' if solidus => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || (0x7F..=0x9F).contains(&(c as u32)) => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
}

/// Copy a string whose JSON escapes are already present, escaping only what still needs it.
fn json_pre_escaped(text: &str, out: &mut String) -> Result<(), Diagnostic> {
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            json_escape(&c.to_string(), out, true);
            continue;
        }
        out.push('\\');
        match chars.next() {
            Some(e @ ('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't')) => out.push(e),
            Some('u') => {
                out.push('u');
                for _ in 0..4 {
                    match chars.next() {
                        Some(d) if d.is_ascii_hexdigit() => out.push(d),
                        _ => return Err(Diagnostic::new("FOJS0007", "invalid JSON escape", "run")),
                    }
                }
            }
            _ => return Err(Diagnostic::new("FOJS0007", "invalid JSON escape", "run")),
        }
    }
    Ok(())
}

/// Decode JSON escapes; only called on text that `json_pre_escaped` has accepted.
fn json_unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn flag(node: crate::node::XNode<'_>, name: &str) -> Result<bool, Diagnostic> {
    for attribute in node.attributes() {
        if attribute.name() == (None, name) {
            return match attribute.string().trim() {
                "true" | "1" => Ok(true),
                "false" | "0" => Ok(false),
                _ => Err(bad_xml(format!("invalid {name} attribute"))),
            };
        }
    }
    Ok(false)
}

fn check_attributes(node: crate::node::XNode<'_>, allowed: &[&str]) -> Result<(), Diagnostic> {
    for attribute in node.attributes() {
        let (namespace, local) = attribute.name();
        match namespace {
            None if allowed.contains(&local) => {}
            None => return Err(bad_xml(format!("unexpected attribute {local}"))),
            Some(FN_NS) => return Err(bad_xml(format!("unexpected attribute {local}"))),
            Some(_) => {}
        }
    }
    Ok(())
}

fn text_only(node: crate::node::XNode<'_>) -> Result<String, Diagnostic> {
    let mut text = String::new();
    for child in node.children() {
        if child.is_text() {
            text.push_str(&child.string());
        } else if child.is_element() {
            return Err(bad_xml("unexpected element content"));
        }
    }
    Ok(text)
}

struct XmlWriter {
    indent: bool,
}

impl XmlWriter {
    fn newline(&self, depth: usize, out: &mut String) {
        if self.indent {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        }
    }
    fn members<'a>(
        node: crate::node::XNode<'a>,
    ) -> Result<Vec<crate::node::XNode<'a>>, Diagnostic> {
        let mut members = vec![];
        for child in node.children() {
            if child.is_element() {
                members.push(child);
            } else if child.is_text() && !child.string().trim().is_empty() {
                return Err(bad_xml("unexpected text content"));
            }
        }
        Ok(members)
    }
    fn value(
        &self,
        node: crate::node::XNode<'_>,
        in_map: bool,
        depth: usize,
        out: &mut String,
    ) -> Result<(), Diagnostic> {
        if node.name().0 != Some(FN_NS) {
            return Err(bad_xml("element is not in the XPath functions namespace"));
        }
        let local = node.name().1;
        // A key attribute outside a map is ignored; inside a map it is required.
        let keyed: &[&str] = &["key", "escaped-key"];
        let has_key = node.attributes().iter().any(|a| a.name() == (None, "key"));
        if in_map && !has_key {
            return Err(bad_xml("map entries require a key attribute"));
        }
        match local {
            "map" => {
                check_attributes(node, keyed)?;
                let members = Self::members(node)?;
                if members.is_empty() {
                    out.push_str("{}");
                    return Ok(());
                }
                out.push('{');
                let mut seen = std::collections::HashSet::new();
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    self.newline(depth + 1, out);
                    let key = member
                        .attributes()
                        .into_iter()
                        .find(|a| a.name() == (None, "key"))
                        .map(|a| a.string())
                        .ok_or_else(|| bad_xml("map entry has no key"))?;
                    let escaped = flag(*member, "escaped-key")?;
                    let mut text = String::new();
                    if escaped {
                        json_pre_escaped(&key, &mut text)?;
                    } else {
                        json_escape(&key, &mut text, true);
                    }
                    let identity = if escaped {
                        json_unescape(&key)
                    } else {
                        key.clone()
                    };
                    if !seen.insert(identity) {
                        return Err(bad_xml("duplicate key in map"));
                    }
                    out.push('"');
                    out.push_str(&text);
                    out.push_str(if self.indent { "\": " } else { "\":" });
                    self.value(*member, true, depth + 1, out)?;
                }
                self.newline(depth, out);
                out.push('}');
            }
            "array" => {
                check_attributes(node, keyed)?;
                let members = Self::members(node)?;
                if members.is_empty() {
                    out.push_str("[]");
                    return Ok(());
                }
                out.push('[');
                for (index, member) in members.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    self.newline(depth + 1, out);
                    self.value(*member, false, depth + 1, out)?;
                }
                self.newline(depth, out);
                out.push(']');
            }
            "string" => {
                let allowed: Vec<&str> = keyed.iter().copied().chain(["escaped"]).collect();
                check_attributes(node, &allowed)?;
                let text = text_only(node)?;
                out.push('"');
                if flag(node, "escaped")? {
                    json_pre_escaped(&text, out)?;
                } else {
                    json_escape(&text, out, true);
                }
                out.push('"');
            }
            "number" => {
                check_attributes(node, keyed)?;
                let text = text_only(node)?;
                match Number::cast("double", text.trim()) {
                    Ok(number) if number.double().is_finite() => out.push_str(&number.string()),
                    _ => return Err(bad_xml("invalid number content")),
                }
            }
            "boolean" => {
                check_attributes(node, keyed)?;
                match text_only(node)?.trim() {
                    "true" | "1" => out.push_str("true"),
                    "false" | "0" => out.push_str("false"),
                    _ => return Err(bad_xml("invalid boolean content")),
                }
            }
            "null" => {
                check_attributes(node, keyed)?;
                if !text_only(node)?.trim().is_empty() {
                    return Err(bad_xml("null element must be empty"));
                }
                out.push_str("null");
            }
            _ => return Err(bad_xml(format!("unknown element {local}"))),
        }
        Ok(())
    }
}

/// `fn:xml-to-json`: convert a `fn:json-to-xml` tree back to JSON text.
pub(crate) fn from_xml(node: crate::node::XNode<'_>, indent: bool) -> Result<String, Diagnostic> {
    let element = if node.is_document() {
        let mut elements = XmlWriter::members(node)?;
        if elements.len() != 1 {
            return Err(bad_xml("document must contain exactly one element"));
        }
        elements.remove(0)
    } else if node.is_element() {
        node
    } else {
        return Err(bad_xml("expected a document or element node"));
    };
    let mut out = String::new();
    XmlWriter { indent }.value(element, false, 0, &mut out)?;
    Ok(out)
}
