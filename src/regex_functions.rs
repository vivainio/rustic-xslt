//! XPath regular expressions translated to a bounded, linear-time regex engine.
use crate::{
    Diagnostic,
    string_functions::string,
    xpath::{Budget, Item, Value},
};
use regex::{Regex, RegexBuilder};
fn error(code: &str, message: &str) -> Diagnostic {
    Diagnostic::new(code, message, "run")
}
fn invalid() -> Diagnostic {
    error("FORX0002", "invalid XPath regular expression")
}
const NAME_START: &str = r":A-Z_a-z\x{C0}-\x{D6}\x{D8}-\x{F6}\x{F8}-\x{2FF}\x{370}-\x{37D}\x{37F}-\x{1FFF}\x{200C}-\x{200D}\x{2070}-\x{218F}\x{2C00}-\x{2FEF}\x{3001}-\x{D7FF}\x{F900}-\x{FDCF}\x{FDF0}-\x{FFFD}\x{10000}-\x{EFFFF}";
/// A compiled pattern: the linear-time engine, or a backtracking matcher when the
/// pattern uses backreferences.
enum Compiled {
    Fast(Regex),
    Backtracking(crate::backtrack::Backtracking),
}
/// Capture spans as byte offsets into the input.
type ByteSpans = Vec<Option<(usize, usize)>>;
impl Compiled {
    fn groups(&self) -> usize {
        match self {
            Self::Fast(re) => re.captures_len() - 1,
            Self::Backtracking(b) => b.groups(),
        }
    }
    fn find_all(&self, input: &str, budget: &mut Budget) -> Result<Vec<ByteSpans>, Diagnostic> {
        match self {
            Self::Fast(re) => re
                .captures_iter(input)
                .map(|caps| {
                    budget.tick()?;
                    Ok((0..caps.len())
                        .map(|i| caps.get(i).map(|m| (m.start(), m.end())))
                        .collect())
                })
                .collect(),
            Self::Backtracking(b) => {
                let chars: Vec<char> = input.chars().collect();
                let mut offsets = Vec::with_capacity(chars.len() + 1);
                let mut at = 0;
                for c in &chars {
                    offsets.push(at);
                    at += c.len_utf8();
                }
                offsets.push(at);
                Ok(b.find_all(&chars, budget)?
                    .into_iter()
                    .map(|spans| {
                        spans
                            .into_iter()
                            .map(|span| span.map(|(s, e)| (offsets[s], offsets[e])))
                            .collect()
                    })
                    .collect())
            }
        }
    }
    fn is_match(&self, input: &str, budget: &mut Budget) -> Result<bool, Diagnostic> {
        match self {
            Self::Fast(re) => Ok(re.is_match(input)),
            Self::Backtracking(_) => Ok(!self.find_all(input, budget)?.is_empty()),
        }
    }
}
fn compile(pattern: &str, flags: &str, budget: &mut Budget) -> Result<Compiled, Diagnostic> {
    match compile_fast(pattern, flags, budget) {
        Err(e) if e.code == "RUST_XSLT_UNSUPPORTED" && e.message.contains("backreferences") => {
            let atoms = |fragment: &str| {
                compile_fast(
                    fragment,
                    &flags.replace(['x', 'm'], ""),
                    &mut Budget::new(crate::Limits::default()),
                )
            };
            Ok(Compiled::Backtracking(crate::backtrack::Backtracking::new(
                pattern, flags, &atoms,
            )?))
        }
        other => other.map(Compiled::Fast),
    }
}
/// XPath forbids stacked quantifiers such as `a**` or `a{2}+`.
fn reject_repeated_quantifiers(chars: &[char]) -> Result<(), Diagnostic> {
    let mut quantified = 0u8; // 1 after a quantifier, 2 after a lazy one
    let mut class = 0usize;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if class > 0 {
            match c {
                '\\' => i += 1,
                '[' => class += 1,
                ']' => class -= 1,
                _ => {}
            }
            i += 1;
            continue;
        }
        match c {
            '\\' => {
                i += 1;
                if matches!(chars.get(i), Some('p' | 'P')) && chars.get(i + 1) == Some(&'{') {
                    while i < chars.len() && chars[i] != '}' {
                        i += 1;
                    }
                }
                quantified = 0;
            }
            '[' => {
                class = 1;
                quantified = 0;
            }
            '*' | '+' | '?' => {
                if c == '?' && quantified == 1 {
                    quantified = 2;
                } else if quantified != 0 {
                    return Err(invalid());
                } else {
                    quantified = 1;
                }
            }
            '{' => {
                let close = chars[i..].iter().position(|c| *c == '}').map(|p| i + p);
                let valid = close.is_some_and(|end| {
                    chars[i + 1..end]
                        .iter()
                        .all(|c| c.is_ascii_digit() || *c == ',')
                        && end > i + 1
                });
                if !valid || quantified != 0 {
                    return Err(invalid());
                }
                quantified = 1;
                i = close.unwrap();
            }
            _ => quantified = 0,
        }
        i += 1;
    }
    Ok(())
}
/// Whether the character class whose body starts at `start` contains a subtraction `-[...]`.
fn has_subtraction(chars: &[char], start: usize) -> bool {
    let mut depth = 1usize;
    let mut j = start;
    while j < chars.len() {
        match chars[j] {
            '\\' => j += 1,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            '-' if depth == 1 && chars.get(j + 1) == Some(&'[') => return true,
            _ => {}
        }
        j += 1;
    }
    false
}
fn compile_fast(pattern: &str, flags: &str, budget: &mut Budget) -> Result<Regex, Diagnostic> {
    for flag in flags.chars() {
        budget.tick()?;
        if !"imsxq".contains(flag) {
            return Err(error("FORX0001", "invalid regular-expression flag"));
        }
    }
    for _ in pattern.bytes() {
        budget.tick()?;
    }
    let translated = if flags.contains('q') {
        regex::escape(pattern)
    } else {
        let chars = pattern.chars().collect::<Vec<_>>();
        reject_repeated_quantifiers(&chars)?;
        let mut result = String::new();
        let mut i = 0;
        let mut class = 0usize;
        let mut groups = 0usize;
        let mut wrapped = false;
        while i < chars.len() {
            let c = chars[i];
            i += 1;
            if flags.contains('x') && class == 0 && matches!(c, ' ' | '\t' | '\r' | '\n') {
                continue;
            }
            match c {
                '\\' => {
                    let escaped = *chars.get(i).ok_or_else(invalid)?;
                    i += 1;
                    if class > 0
                        && matches!(
                            escaped,
                            's' | 'S' | 'w' | 'W' | 'i' | 'I' | 'c' | 'C' | 'd' | 'D' | 'p' | 'P'
                        )
                    {
                        // A multi-character escape cannot be an end point of a range.
                        let backslash = i - 2;
                        let after_range = backslash >= 2
                            && chars[backslash - 1] == '-'
                            && !matches!(chars[backslash - 2], '[' | '^' | '\\');
                        let before_range = !matches!(escaped, 'p' | 'P')
                            && chars.get(i) == Some(&'-')
                            && !matches!(chars.get(i + 1), Some(']') | Some('[') | None);
                        if after_range || before_range {
                            return Err(invalid());
                        }
                    }
                    match escaped {
                        'i' | 'I' | 'c' | 'C' => {
                            result.push('[');
                            if escaped.is_ascii_uppercase() {
                                result.push('^');
                            }
                            result.push_str(NAME_START);
                            if matches!(escaped, 'c' | 'C') {
                                result.push_str(r"\-\.0-9\x{B7}\x{300}-\x{36F}\x{203F}-\x{2040}");
                            }
                            result.push(']');
                        }
                        's' => result.push_str(r"[ \t\r\n]"),
                        'S' => result.push_str(r"[^ \t\r\n]"),
                        'w' => result.push_str(r"[^\p{P}\p{Z}\p{C}]"),
                        'W' => result.push_str(r"[\p{P}\p{Z}\p{C}]"),
                        '1'..='9' if class > 0 => return Err(invalid()),
                        '1'..='9' => {
                            return Err(error(
                                "RUST_XSLT_UNSUPPORTED",
                                "regular-expression backreferences are not implemented",
                            ));
                        }
                        'p' | 'P' => {
                            if chars.get(i) != Some(&'{') {
                                return Err(invalid());
                            }
                            let start = i;
                            i += 1;
                            while i < chars.len() && chars[i] != '}' {
                                i += 1;
                            }
                            if i == chars.len() {
                                return Err(invalid());
                            }
                            let property = chars[start + 1..i].iter().collect::<String>();
                            if let Some(block) = property.strip_prefix("Is") {
                                let class = crate::unicode_blocks::class(block, escaped == 'P')
                                    .ok_or_else(invalid)?;
                                result.push_str(&class);
                                i += 1;
                                continue;
                            }
                            // XPath accepts Unicode general categories, not engine-specific scripts/properties.
                            if ![
                                "L", "Lu", "Ll", "Lt", "Lm", "Lo", "M", "Mn", "Mc", "Me", "N",
                                "Nd", "Nl", "No", "P", "Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po",
                                "Z", "Zs", "Zl", "Zp", "S", "Sm", "Sc", "Sk", "So", "C", "Cc",
                                "Cf", "Cs", "Co", "Cn",
                            ]
                            .contains(&property.as_str())
                            {
                                return Err(invalid());
                            }
                            result.push('\\');
                            result.push(escaped);
                            result.extend(chars[start..=i].iter());
                            i += 1;
                        }
                        'n' | 'r' | 't' | 'd' | 'D' | '\\' | '|' | '.' | '-' | '^' | '$' | '?'
                        | '*' | '+' | '{' | '}' | '(' | ')' | '[' | ']' => {
                            result.push('\\');
                            result.push(escaped);
                        }
                        _ => return Err(invalid()),
                    }
                }
                '[' => {
                    // A nested class is only valid as the subtrahend of `-[...]`.
                    if class > 0 && (i < 2 || chars[i - 2] != '-') {
                        return Err(invalid());
                    }
                    class += 1;
                    if class == 1 && chars.get(i) == Some(&'^') && has_subtraction(&chars, i) {
                        // `[^a-[b]]` is "not a, then minus b": keep the negation inside.
                        wrapped = true;
                        result.push('[');
                    }
                    result.push(c);
                }
                ']' => {
                    if class == 0 {
                        return Err(invalid());
                    }
                    class -= 1;
                    result.push(c);
                }
                '-' if class > 0 && chars.get(i) == Some(&'[') => {
                    // Subtraction needs a minuend inside the class.
                    if i < 2 || matches!(chars[i - 2], '[' | '^') {
                        return Err(invalid());
                    }
                    if class == 1 && wrapped {
                        result.push(']');
                        wrapped = false;
                    }
                    result.push_str("--");
                }
                '-' if class > 0
                    && chars.get(i) == Some(&'-')
                    && chars.get(i + 1) != Some(&'[') =>
                {
                    return Err(invalid());
                }
                '&' | '~' if class > 0 => {
                    result.push('\\');
                    result.push(c);
                }
                '.' if class == 0 && !flags.contains('s') => result.push_str(r"[^\n\r]"),
                '(' if class == 0 => {
                    groups += 1;
                    if groups > 128 {
                        return Err(error("XPDY0130", "regex nesting limit exceeded"));
                    }
                    if chars.get(i) == Some(&'?') && (chars.get(i + 1) != Some(&':')) {
                        return Err(invalid());
                    }
                    result.push(c);
                }
                ')' if class == 0 => {
                    groups = groups.saturating_sub(1);
                    result.push(c);
                }
                _ => result.push(c),
            }
        }
        result
    };
    RegexBuilder::new(&translated)
        .case_insensitive(flags.contains('i'))
        .multi_line(flags.contains('m'))
        .dot_matches_new_line(flags.contains('s'))
        .size_limit(1 << 20)
        .dfa_size_limit(1 << 20)
        .nest_limit(256)
        .build()
        .map_err(|e| match e {
            regex::Error::CompiledTooBig(_) => {
                error("XPDY0130", "compiled regex size limit exceeded")
            }
            _ => invalid(),
        })
}
#[derive(Debug)]
enum Replacement {
    Text(String),
    Group(usize),
}
fn replacement(source: &str, groups: usize, literal: bool) -> Result<Vec<Replacement>, Diagnostic> {
    if literal {
        return Ok(vec![Replacement::Text(source.into())]);
    }
    let chars = source.chars().collect::<Vec<_>>();
    let mut i = 0;
    let mut result = vec![];
    let mut text = String::new();
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '\\' {
            let escaped = *chars
                .get(i)
                .ok_or_else(|| error("FORX0004", "invalid replacement escape"))?;
            i += 1;
            if !matches!(escaped, '\\' | '$') {
                return Err(error("FORX0004", "invalid replacement escape"));
            }
            text.push(escaped);
        } else if c == '$' {
            let start = i;
            while chars.get(i).is_some_and(char::is_ascii_digit) {
                i += 1;
            }
            if start == i {
                return Err(error(
                    "FORX0004",
                    "replacement dollar must be followed by a digit",
                ));
            }
            if !text.is_empty() {
                result.push(Replacement::Text(std::mem::take(&mut text)));
            }
            let mut end = i;
            let mut number = chars[start..end]
                .iter()
                .collect::<String>()
                .parse::<usize>()
                .unwrap_or(usize::MAX);
            while number > groups && end - start > 1 {
                end -= 1;
                number = chars[start..end]
                    .iter()
                    .collect::<String>()
                    .parse::<usize>()
                    .unwrap_or(usize::MAX);
            }
            result.push(Replacement::Group(number));
            text.extend(chars[end..i].iter());
        } else {
            text.push(c);
        }
    }
    if !text.is_empty() {
        result.push(Replacement::Text(text));
    }
    Ok(result)
}
fn append(result: &mut String, text: &str, budget: &mut Budget) -> Result<(), Diagnostic> {
    budget.charge(text.len())?;
    result.push_str(text);
    Ok(())
}
pub(crate) fn evaluate<'a>(
    name: &str,
    args: &[Value<'a>],
    budget: &mut Budget,
) -> Result<Value<'a>, Diagnostic> {
    let input = string(&args[0], true, false)?;
    if name == "tokenize" && args.len() == 1 {
        budget.charge(input.len())?;
        return Ok(input
            .split([' ', '\t', '\r', '\n'])
            .filter(|s| !s.is_empty())
            .map(|s| Item::String(s.into()))
            .collect());
    }
    let pattern = string(&args[1], false, false)?;
    let flags = args
        .get(if name == "replace" { 3 } else { 2 })
        .map(|a| string(a, false, false))
        .transpose()?
        .unwrap_or_default();
    let regex = compile(&pattern, &flags, budget)?;
    let work = input
        .len()
        .checked_add(1)
        .and_then(|n| n.checked_mul(pattern.len().saturating_add(1)))
        .ok_or_else(|| error("XPDY0130", "regex work limit exceeded"))?;
    budget.charge(work)?;
    if name == "matches" {
        return Ok(vec![Item::Boolean(regex.is_match(&input, budget)?)]);
    }
    if regex.is_match("", budget)? {
        return Err(error("FORX0003", "pattern matches an empty string"));
    }
    if name == "tokenize" {
        if input.is_empty() {
            return Ok(vec![]);
        }
        let mut parts = vec![];
        let mut previous = 0;
        for spans in regex.find_all(&input, budget)? {
            let (start, end) = spans[0].unwrap();
            budget.tick()?;
            parts.push(Item::String(input[previous..start].into()));
            previous = end;
        }
        parts.push(Item::String(input[previous..].into()));
        return Ok(parts);
    }
    let replace = string(&args[2], false, false)?;
    budget.charge(replace.len())?;
    let parts = replacement(&replace, regex.groups(), flags.contains('q'))?;
    let mut result = String::new();
    let mut previous = 0;
    for captures in regex.find_all(&input, budget)? {
        budget.tick()?;
        let (start, end) = captures[0].unwrap();
        append(&mut result, &input[previous..start], budget)?;
        for part in &parts {
            let text = match part {
                Replacement::Text(s) => s.as_str(),
                Replacement::Group(n) => captures
                    .get(*n)
                    .copied()
                    .flatten()
                    .map_or("", |(s, e)| &input[s..e]),
            };
            append(&mut result, text, budget)?;
        }
        previous = end;
    }
    append(&mut result, &input[previous..], budget)?;
    Ok(vec![Item::String(result)])
}

/// One piece of `xsl:analyze-string` input: a match with its capture groups
/// (index 0 is the whole match; unmatched groups are empty) or the text between matches.
pub(crate) enum Segment {
    Match(Vec<String>),
    NonMatch(String),
}
pub(crate) fn analyze(
    input: &str,
    pattern: &str,
    flags: &str,
    budget: &mut Budget,
) -> Result<Vec<Segment>, Diagnostic> {
    let regex = compile(pattern, flags, budget)?;
    // XSLT 3.0 allows a pattern that matches the empty string (XTDE1150 was dropped).
    budget.charge(
        input
            .len()
            .saturating_add(1)
            .saturating_mul(pattern.len().saturating_add(1)),
    )?;
    let mut segments = vec![];
    let mut previous = 0;
    for captures in regex.find_all(input, budget)? {
        budget.tick()?;
        let (start, end) = captures[0].unwrap();
        if start > previous {
            segments.push(Segment::NonMatch(input[previous..start].into()));
        }
        segments.push(Segment::Match(
            captures
                .iter()
                .map(|span| span.map_or(String::new(), |(s, e)| input[s..e].into()))
                .collect(),
        ));
        previous = end;
    }
    if previous < input.len() {
        segments.push(Segment::NonMatch(input[previous..].into()));
    }
    Ok(segments)
}

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
/// The serialized `fn:analyze-string-result` tree for `fn:analyze-string`.
pub(crate) fn analyze_xml(
    input: &str,
    pattern: &str,
    flags: &str,
    budget: &mut Budget,
) -> Result<String, Diagnostic> {
    let regex = compile(pattern, flags, budget)?;
    if regex.is_match("", budget)? {
        return Err(error("FORX0003", "pattern matches an empty string"));
    }
    budget.charge(
        input
            .len()
            .saturating_add(1)
            .saturating_mul(pattern.len().saturating_add(1)),
    )?;
    let mut xml =
        String::from("<analyze-string-result xmlns=\"http://www.w3.org/2005/xpath-functions\">");
    let mut previous = 0;
    for captures in regex.find_all(input, budget)? {
        budget.tick()?;
        let (start, end) = captures[0].unwrap();
        if start > previous {
            xml.push_str("<non-match>");
            xml.push_str(&escape_xml(&input[previous..start]));
            xml.push_str("</non-match>");
        }
        xml.push_str("<match>");
        // Groups nest by position: walk the match text opening and closing group elements.
        let mut groups: Vec<(usize, usize, usize)> = captures
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(number, span)| span.map(|(s, e)| (number, s, e)))
            .collect();
        groups.sort_by_key(|&(number, s, e)| (s, std::cmp::Reverse(e), number));
        let mut open: Vec<usize> = vec![];
        let mut position = start;
        let mut index = 0;
        loop {
            // Close groups that end here, then open groups that start here.
            while let Some(&top) = open.last() {
                let (_, _, e) = groups.iter().find(|g| g.0 == top).copied().unwrap();
                if e == position {
                    open.pop();
                    xml.push_str("</group>");
                } else {
                    break;
                }
            }
            while index < groups.len() && groups[index].1 == position {
                let (number, _, e) = groups[index];
                xml.push_str(&format!("<group nr=\"{number}\">"));
                index += 1;
                if e == position {
                    xml.push_str("</group>");
                } else {
                    open.push(number);
                }
            }
            if position >= end {
                break;
            }
            // The next boundary: the end of the innermost open group or the next group start.
            let next_end = open
                .last()
                .map(|top| groups.iter().find(|g| g.0 == *top).unwrap().2);
            let next_start = groups.get(index).map(|g| g.1);
            let boundary = [next_end, next_start, Some(end)]
                .into_iter()
                .flatten()
                .min()
                .unwrap();
            xml.push_str(&escape_xml(&input[position..boundary]));
            position = boundary;
        }
        xml.push_str("</match>");
        previous = end;
    }
    if previous < input.len() {
        xml.push_str("<non-match>");
        xml.push_str(&escape_xml(&input[previous..]));
        xml.push_str("</non-match>");
    }
    xml.push_str("</analyze-string-result>");
    budget.charge(xml.len())?;
    Ok(xml)
}
