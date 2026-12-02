#!/usr/bin/env python3
"""Development-only, partial W3C XSLT catalog runner. No implied conformance.

Missing setup/assertion support is a harness_error, never a passing/hidden case.
Engine gaps are failures. Profile exclusions are named and counted separately.
"""
import argparse
import time
import codecs
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from xml.dom import Node, minidom
from xml.parsers.expat import ExpatError
from urllib.parse import urljoin, urlsplit, unquote
from xml.sax.saxutils import quoteattr

NS = "{http://www.w3.org/2012/10/xslt-test-catalog}"
XSL = "{http://www.w3.org/1999/XSL/Transform}"
PIN = "fddf1cf920087e791f13315d68dfbe874d97dc56"
ROOT = Path(__file__).resolve().parents[2]
NAMESPACES = {}

class HarnessError(Exception):
    pass

class ProfileExcluded(Exception):
    pass

def parse_catalog(path):
    bindings, pending, stack = {}, [], []
    for event, value in ET.iterparse(path, events=("start-ns", "start", "end")):
        if event == "start-ns":
            pending.append(value)
        elif event == "start":
            stack.append(bindings)
            bindings = dict(bindings)
            bindings.update(pending)
            pending.clear()
            NAMESPACES[id(value)] = dict(bindings)
        else:
            bindings = stack.pop()
    return value


def assert_stylesheet(assertion):
    bindings = NAMESPACES.get(id(assertion), {})
    prefix = "_harness_xsl"
    while prefix in bindings:
        prefix += "_"
    declarations = [f'xmlns:{prefix}="http://www.w3.org/1999/XSL/Transform"']
    for p, uri in bindings.items():
        if p and p != "xml":
            declarations.append(f"xmlns:{p}={quoteattr(uri)}")
    expression = quoteattr("boolean((" + text(assertion) + "))")
    return (f'<{prefix}:stylesheet version="3.0" {" ".join(declarations)}>'
            f'<{prefix}:output method="text"/>'
            f'<{prefix}:variable name="result" select="/"/>'
            f'<{prefix}:template match="/"><{prefix}:value-of select={expression}/></{prefix}:template>'
            f'</{prefix}:stylesheet>')

def tag(node):
    return node.tag.removeprefix(NS)

def children(node, name):
    return node.findall(NS + name)

def child(node, name):
    return node.find(NS + name)

def text(node):
    return "".join(node.itertext())

def check_attrs(node, allowed):
    unknown = set(node.attrib) - set(allowed)
    if unknown:
        raise HarnessError(f"unsupported {tag(node)} attributes: {sorted(unknown)}")

def read_resource(node, base):
    if node.get("file"):
        path = (base / node.get("file")).resolve()
        # Test catalogs are local trusted development inputs. No network fetching.
        if "://" in node.get("file"):
            raise HarnessError("network catalog resource")
        try:
            return path.read_text(encoding="utf-8-sig")
        except UnicodeError as error:
            raise HarnessError(f"unsupported non-UTF-8 catalog resource: {path}") from error
    content = child(node, "content")
    if content is not None:
        return text(content)
    raise HarnessError(f"{tag(node)} requires file or content")

def resource_uri(node, base):
    if node.get("uri"):
        return urljoin(base.resolve().as_uri() + "/", node.get("uri"))
    if node.get("file"):
        return (base / node.get("file")).resolve().as_uri()
    return None

def package_info(text):
    """The name and version of an xsl:package document, or None when it is something else."""
    try:
        root = ET.fromstring(text)
    except ET.ParseError:
        return None
    if root.tag != XSL + "package":
        return None
    return root.get("name"), root.get("package-version", "1.0")

def add_package(target, part, base):
    """Register a secondary package; the engine asks for it by name and version."""
    check_attrs(part, ["file", "uri", "role", "package-version", "name"])
    text = read_resource(part, base)
    info = package_info(text) or (None, "1.0")
    # The catalog may state the package name (as uri) and version; otherwise read them from the file.
    name = part.get("uri") or part.get("name") or info[0]
    if name is None:
        raise HarnessError("secondary package has no name")
    version = part.get("package-version") or info[1]
    target.setdefault("packages", []).append({"name": name, "version": version, "text": text})

def stylesheet_modules(stylesheet, uri, suite_root, resources):
    """Map local xsl:include/import files without fetching network resources."""
    root = suite_root.resolve()
    pending = [(stylesheet, uri)]
    seen = set()
    while pending:
        content, module_uri = pending.pop()
        if not module_uri or module_uri in seen:
            continue
        seen.add(module_uri)
        if len(seen) > 256:
            raise HarnessError("stylesheet module discovery limit exceeded")
        try:
            document = ET.fromstring(content)
        except ET.ParseError:
            continue  # Leave malformed modules to the engine's parser.
        document_base = urljoin(module_uri, document.get("{http://www.w3.org/XML/1998/namespace}base", ""))
        for declaration in document:
            if declaration.tag not in {XSL + "include", XSL + "import"} or declaration.get("href") is None:
                continue
            base = urljoin(document_base, declaration.get("{http://www.w3.org/XML/1998/namespace}base", ""))
            target = urljoin(base, declaration.get("href"))
            if target in resources:
                pending.append((resources[target], target))
                continue
            parts = urlsplit(target)
            if parts.scheme != "file" or parts.netloc not in {"", "localhost"} or parts.query or parts.fragment:
                continue
            path = Path(unquote(parts.path)).resolve()
            if not path.is_relative_to(root) or not path.is_file():
                continue
            try:
                module = path.read_text(encoding="utf-8-sig")
            except UnicodeError as error:
                raise HarnessError(f"unsupported non-UTF-8 stylesheet module: {path}") from error
            resources[target] = module
            pending.append((module, target))

def component_name(node):
    """Resolve catalog QName attributes in their own namespace scope."""
    name = node.get("name", "").strip()
    ncname = r"[A-Za-z_][A-Za-z0-9_.-]*"
    if re.fullmatch(ncname, name):
        return name
    if match := re.fullmatch(r"Q\{([^{}]*)\}(" + ncname + r")", name):
        uri, local = match.groups()
        uri = " ".join(re.findall(r"[^ \t\r\n]+", uri))
        return f"Q{{{uri}}}{local}" if uri else local
    if match := re.fullmatch(f"({ncname}):({ncname})", name):
        prefix, local = match.groups()
        uri = NAMESPACES.get(id(node), {}).get(prefix)
        if uri is None:
            raise HarnessError(f"unbound catalog name prefix: {prefix}")
        return f"Q{{{uri}}}{local}" if uri else local
    raise HarnessError(f"invalid catalog component name: {name}")

def parameters(nodes, allow_tunnel=False, tunnel=False, statics=None):
    result, seen = {}, set()
    for p in nodes:
        if tag(p) != "param":
            raise HarnessError(f"unsupported initial-entry child: {tag(p)}")
        check_attrs(p, ["name", "select", "static", "tunnel", "as"])
        is_static = p.get("static", "no") in {"yes", "true", "1"}
        if p.get("static", "no") not in {"no", "false", "0", "yes", "true", "1"}:
            raise HarnessError("invalid catalog static flag")
        if is_static and statics is None:
            raise HarnessError("static catalog parameters")
        flag = p.get("tunnel", "no").strip()
        if flag not in {"yes", "true", "1", "no", "false", "0"}:
            raise HarnessError("invalid catalog tunnel flag")
        is_tunnel = flag in {"yes", "true", "1"}
        if is_tunnel and not allow_tunnel:
            raise HarnessError("global tunnel catalog parameters")
        s = p.get("select", "").strip()
        if re.fullmatch(r"'(?:[^']|'')*'|\"(?:[^\"]|\"\")*\"", s):
            value = s[1:-1].replace(s[0] * 2, s[0])
        elif re.fullmatch(r"[+-]?[0-9]+", s):
            value = {"type": "integer", "value": s}
        elif re.fullmatch(r"[+-]?(?:[0-9]+\.[0-9]*|\.[0-9]+)", s):
            value = {"type": "decimal", "value": s}
        elif re.fullmatch(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)[eE][+-]?[0-9]+", s):
            value = {"type": "double", "value": s}
        elif s in {"true()", "false()"}:
            value = s == "true()"
        elif s == "()":
            value = {"type": "empty"}
        else:
            raise HarnessError("unsupported catalog parameter expression")
        declared = p.get("as")
        if declared is not None:
            # Only accept declarations the literal already satisfies; no coercion is done.
            actual = ("xs:string" if isinstance(value, str) else
                      "xs:boolean" if isinstance(value, bool) else value.get("type"))
            if declared.strip() not in {actual, f"xs:{actual}"} or actual == "empty":
                raise HarnessError(f"unsupported catalog parameter type: {declared}")
        name = component_name(p)
        if name in seen:
            raise HarnessError(f"duplicate catalog parameter: {name}")
        seen.add(name)
        if is_static:
            if is_tunnel:
                raise HarnessError("static tunnel parameter")
            statics[name] = value
        elif is_tunnel == tunnel:
            result[name] = value
    return result

def environment(node, registry, seen=()):
    result = {"source": "", "params": {}}
    base = registry.get(id(node), (None, Path()))[1]
    reference = node.get("ref")
    if reference:
        if reference in seen or reference not in registry:
            raise HarnessError(f"unresolved/cyclic environment {reference}")
        parent, _ = registry[reference]
        result = environment(parent, registry, (*seen, reference))
    for part in node:
        kind = tag(part)
        if kind == "source":
            check_attrs(part, ["role", "file", "uri", "validation", "streaming"])
            role = part.get("role")
            if role not in {None, "."} or part.get("validation", "skip") != "skip":
                raise HarnessError("source variable bindings or validation")
            content = read_resource(part, base)
            uri = resource_uri(part, base)
            if role is None:
                if uri is None:
                    raise HarnessError("unbound source requires a URI")
                result.setdefault("resources", {})[uri] = content
            else:
                result["source"] = content
                if uri:
                    result["sourceURI"] = uri
                else:
                    result.pop("sourceURI", None)
        elif kind == "stylesheet" and part.get("role") == "secondary":
            # A module reached by xsl:include or xsl:import, not an entry point.
            check_attrs(part, ["file", "uri", "role"])
            uri = resource_uri(part, base)
            if uri is None:
                raise HarnessError("secondary stylesheet requires a URI")
            result.setdefault("resources", {})[uri] = read_resource(part, base)
        elif kind == "stylesheet":
            check_attrs(part, ["file", "uri", "role", "package-version", "name"])
            result["stylesheet"] = read_resource(part, base)
            uri = resource_uri(part, base)
            if uri:
                result["stylesheetURI"] = uri
            else:
                result.pop("stylesheetURI", None)
        elif kind == "package" and part.get("role") != "principal":
            add_package(result, part, base)
        elif kind == "package":
            check_attrs(part, ["file", "uri", "role"])
            result["stylesheet"] = read_resource(part, base)
            uri = resource_uri(part, base)
            if uri:
                result["stylesheetURI"] = uri
            else:
                result.pop("stylesheetURI", None)
        elif kind == "resource":
            check_attrs(part, ["file", "uri", "media-type"])
            uri = resource_uri(part, base)
            if uri is None:
                raise HarnessError("resource requires a URI")
            result.setdefault("resources", {})[uri] = read_resource(part, base)
        elif kind == "param":
            result["params"].update(parameters([part], statics=result.setdefault("staticParams", {})))
        elif kind == "collection":
            check_attrs(part, ["uri"])
            members = []
            for member in part:
                if tag(member) != "source":
                    raise HarnessError("unsupported collection member")
                check_attrs(member, ["file", "uri", "validation"])
                member_uri = resource_uri(member, base)
                if member.get("file"):
                    member.set("file", member.get("file").split("#")[0])
                if member_uri is None or member.get("validation", "skip") != "skip":
                    raise HarnessError("collection member requires a URI")
                result.setdefault("resources", {})[member_uri.split("#")[0]] = read_resource(member, base)
                members.append(member_uri)
            result.setdefault("collections", {})[part.get("uri", "")] = members
        elif kind == "collation":
            # Standard UCA collations are built into the engine; custom ones cannot be registered.
            check_attrs(part, ["uri", "default"])
            if not part.get("uri", "").startswith("http://www.w3.org/2013/collation/UCA") or part.get("default"):
                raise HarnessError(f"unsupported collation: {part.get('uri')}")
        else:
            raise HarnessError(f"unsupported environment component: {kind}")
    return result

def dependencies(node):
    dep = child(node, "dependencies")
    if dep is None:
        return
    for d in dep:
        kind, value = tag(d), d.get("value", "")
        positive = d.get("satisfied", "true") != "false"
        if kind == "spec":
            versions = {"XSLT10": 10, "XSLT20": 20, "XSLT30": 30, "XSLT40": 40}
            alternatives = value.split()
            if not alternatives or any(v.removesuffix("+") not in versions for v in alternatives):
                raise HarnessError(f"unknown spec dependency: {value}")
            matches = any(versions[v.removesuffix("+")] <= 30 if v.endswith("+")
                          else versions[v] == 30 for v in alternatives)
            if matches != positive:
                raise ProfileExcluded(f"processor version dependency: {value}, satisfied={positive}")
        elif kind == "feature" and value in {"streaming", "schema_aware", "schemaImport", "schemaValidation", "schemaAware", "static_typing", "staticTyping", "streaming-fallback"}:
            if positive:
                raise ProfileExcluded(f"optional processor profile: {value}")
        elif kind == "additional_normalization_form":
            # normalize-unicode and the output parameter support NFC, NFD, NFKC and NFKD.
            supported = "fully-normalized" not in value
            if supported != positive:
                raise ProfileExcluded(f"normalization forms: {value}, satisfied={positive}")
        elif kind == "package_version_resolution":
            # The driver resolves a version range to the highest matching version.
            supported = value in {"highest_version", "unspecified"}
            if supported != positive:
                raise ProfileExcluded(f"package version resolution: {value}, satisfied={positive}")
        elif kind == "unicode-version":
            # Run these cases and report the real outcome; no version is excluded.
            pass
        elif kind == "combinations_for_numbering":
            # Processor-defined numbering sequences (circled, parenthesized and similar digits)
            # that this engine does not implement: the test applies only to processors that do.
            if positive:
                raise ProfileExcluded(f"requires numbering combination {value}")
        elif kind == "feature" and value in {"backwards_compatibility", "namespace_axis", "serialization", "XPath_3.1", "dynamic_evaluation", "higher_order_functions", "disabling_output_escaping"}:
            if not positive:
                raise ProfileExcluded(f"requires processor without {value}")
        else:
            raise HarnessError(f"unsupported dependency: {kind}={value}, satisfied={positive}")

def strip_declaration(xml):
    xml = xml.removeprefix("\ufeff")
    if xml.startswith("<?xml") and len(xml) > 5 and xml[5].isspace():
        end = xml.find("?>")
        if end < 0:
            raise ValueError("unterminated declaration")
        xml = xml[end + 2:]
    return xml

def fragment(xml):
    value = strip_declaration(xml)
    try:
        document = minidom.parseString(value)
    except ExpatError:
        return minidom.parseString("<_result>" + value + "</_result>").documentElement
    # XML document parsing excludes prolog/epilog whitespace from the XDM tree.
    # Keep comments/PIs and the document element; a DTD is not an XDM node.
    result = minidom.parseString("<_result/>").documentElement
    for child in document.childNodes:
        if child.nodeType != Node.DOCUMENT_TYPE_NODE:
            result.appendChild(result.ownerDocument.importNode(child, True))
    return result

def canonical(node, ignore_prefixes=False):
    def name(n):
        return n.namespaceURI or "", n.localName or "", "" if ignore_prefixes else n.prefix or ""
    if node.nodeType == Node.ELEMENT_NODE:
        attrs = sorted((name(a), a.value) for a in node.attributes.values() if a.namespaceURI != "http://www.w3.org/2000/xmlns/")
        contents = []
        for c in node.childNodes:
            item = canonical(c, ignore_prefixes)
            if item[0] == "text" and contents and contents[-1][0] == "text":
                contents[-1] = ("text", contents[-1][1] + item[1])
            else:
                contents.append(item)
        return "element", name(node), attrs, contents
    if node.nodeType in (Node.TEXT_NODE, Node.CDATA_SECTION_NODE):
        return "text", node.data
    if node.nodeType == Node.COMMENT_NODE:
        return "comment", node.data
    if node.nodeType == Node.PROCESSING_INSTRUCTION_NODE:
        return "pi", node.target, node.data
    raise HarnessError(f"unsupported result node type {node.nodeType}")

def string_value(node):
    if node.nodeType in (Node.TEXT_NODE, Node.CDATA_SECTION_NODE):
        return node.data
    return "".join(string_value(c) for c in node.childNodes) if node.nodeType == Node.ELEMENT_NODE else ""

def preflight(assertion):
    kind = tag(assertion)
    if kind == "assert-result-document":
        check_attrs(assertion, ["uri"])
        if "uri" not in assertion.attrib or len(assertion) != 1:
            raise HarnessError("assert-result-document requires a URI and exactly one assertion")
        preflight(assertion[0])
    elif kind == "assert-message":
        # Only a single string-value check on a message is understood; anything else would
        # need messages as XDM nodes.
        check_attrs(assertion, [])
        if len(assertion) != 1 or tag(assertion[0]) != "assert-string-value":
            raise HarnessError("assert-message supports only one assert-string-value")
        preflight(assertion[0])
    elif kind in {"all-of", "any-of", "not"}:
        if not len(assertion):
            raise HarnessError(f"empty {kind}")
        for a in assertion:
            preflight(a)
    elif kind in {"assert-eq", "assert-deep-eq", "assert-count", "assert-type", "assert-empty",
                  "assert-true", "assert-false"}:
        if not FUNCTION_ENTRY_PENDING:
            raise HarnessError(f"unsupported assertion: {kind}")
    elif kind not in {"error", "assert-serialization-error", "serialization-matches", "assert-xml", "assert-serialization", "assert-string-value", "assert"}:
        raise HarnessError(f"unsupported assertion: {kind}")
    else:
        allowed = {"error": ["code"], "assert-serialization-error": ["code"], "serialization-matches": ["file", "flags"], "assert-xml": ["file", "ignore-prefixes"], "assert-serialization": ["file", "ignore-prefixes", "method", "encoding"], "assert-string-value": ["normalize-space"], "assert": []}[kind]
        check_attrs(assertion, allowed)
        if kind == "serialization-matches" and any(flag not in "smixq" for flag in assertion.get("flags", "")):
            raise HarnessError("unsupported serialization regex flags")
        if kind == "assert-serialization":
            if assertion.get("method", "xml") not in {"xml", "xml-fragment", "html", "xhtml", "text", "json", "adaptive"}:
                raise HarnessError(f"unsupported serialization assertion method: {assertion.get('method')}")
            try:
                codecs.lookup(assertion.get("encoding", "utf-8-sig"))
            except LookupError as e:
                raise HarnessError(f"unsupported expected-result encoding: {assertion.get('encoding')}") from e
        for attribute in {"ignore-prefixes", "normalize-space"} & set(assertion.attrib):
            if assertion.get(attribute) not in {"true", "false", "0", "1"}:
                raise HarnessError(f"invalid assertion boolean: {attribute}")

FUNCTION_ENTRY_PENDING = False
FUNCTION_ENTRY = None  # the request of the running test when it enters through initial-function

def function_check(a):
    # XPath over $result (the initial function's return value) for the sequence assertions.
    kind, expression = tag(a), text(a).strip()
    if kind == "assert-eq":
        return f"$result eq ({expression})"
    if kind == "assert-deep-eq":
        return f"deep-equal($result, ({expression}))"
    if kind == "assert-count":
        return f"count($result) = {expression}"
    if kind == "assert-type":
        return f"$result instance of {expression}"
    if kind == "assert-empty":
        return "empty($result)"
    if kind == "assert-true":
        return "$result eq true()"
    if kind == "assert-false":
        return "$result eq false()"
    return None

def assertion(a, response, base, driver=None):
    kind = tag(a)
    if FUNCTION_ENTRY is not None and not response.get("diagnostics") and function_check(a):
        if driver is None:
            raise HarnessError("initial-function assertion requires the engine driver")
        checked = driver.call({**FUNCTION_ENTRY, "initialFunctionCheck": function_check(a)})
        if checked.get("diagnostics"):
            e = checked["diagnostics"][0]
            raise HarnessError(f"initial-function assertion could not be evaluated: {e['code']}: {e['message']}")
        answer = re.sub(r"^<\?xml[^>]*\?>", "", checked.get("output", ""))
        if answer not in {"true", "false"}:
            raise HarnessError("initial-function assertion returned no boolean")
        return answer == "true", f"{kind} was false"
    if kind == "all-of":
        results = [assertion(c, response, base, driver) for c in a]
        return all(r[0] for r in results), "; ".join(r[1] for r in results if not r[0])
    if kind == "any-of":
        results = [assertion(c, response, base, driver) for c in a]
        return any(r[0] for r in results), "; ".join(r[1] for r in results)
    if kind == "not":
        if len(a) != 1:
            raise HarnessError("not requires one assertion")
        if response.get("diagnostics"):
            return False, "unexpected error in negated assertion"
        ok, reason = assertion(a[0], response, base, driver)
        return not ok, "negated assertion: " + reason
    if kind == "assert-message":
        # Some message the stylesheet emitted must satisfy the nested assertion.
        messages = response.get("messages", [])
        details = []
        for message in messages:
            nested = {"output": message, "method": "text", "diagnostics": [], "documents": {}}
            ok, reason = assertion(a[0], nested, base, driver)
            if ok:
                return True, ""
            details.append(reason)
        return False, f"no message matched; got {len(messages)} message(s): " + "; ".join(details)
    errors = response.get("diagnostics", [])
    if kind in {"error", "assert-serialization-error"}:
        codes = a.get("code", "").split()
        if not codes:
            raise HarnessError("missing expected error code")
        actual = [e["code"] for e in errors]
        if kind == "assert-serialization-error":
            actual = [code for code in actual if code.startswith("SE")]
        ok = any(c in codes or "*" in codes and not c.startswith(("RUST_", "INTERNAL")) for c in actual)
        detail = "".join(f" ({e.get('message', '')})" for e in errors if e["code"].startswith("RUST_"))
        return ok, f"expected error {codes}; got {actual}{detail}"
    if errors:
        e = errors[0]
        return False, f"{e['code']}: {e['message']}"
    output = response.get("output", "")
    if kind == "assert":
        if driver is None or response.get("method") != "xml":
            raise HarnessError("XPath assertions currently require an XML result document and a driver")
        evaluated = driver.call({"stylesheet": assert_stylesheet(a), "source": output})
        if evaluated.get("diagnostics"):
            e = evaluated["diagnostics"][0]
            raise HarnessError(f"XPath assertion could not be evaluated: {e['code']}: {e['message']}")
        if evaluated.get("output") not in {"true", "false"}:
            raise HarnessError("XPath assertion returned no boolean")
        return evaluated["output"] == "true", "XPath assertion was false"

    if kind == "assert-result-document":
        documents = response.get("documents", {})
        if not isinstance(documents, dict) or not all(isinstance(uri, str) and isinstance(value, str) for uri, value in documents.items()):
            raise HarnessError("invalid secondary document response")
        # An implementation-defined logical base; no resources are fetched.
        result_base = "file:///__rust_xslt_result__/"
        expected_uri = urljoin(result_base, a.get("uri", ""))
        matches = [value for uri, value in documents.items() if urljoin(result_base, uri) == expected_uri]
        if len(matches) != 1:
            return False, f"expected one result document for {a.get('uri')!r}; got {len(matches)}"
        nested = {"output": matches[0], "method": "xml", "diagnostics": [], "documents": documents}
        return assertion(a[0], nested, base, driver)

    if kind == "serialization-matches":
        if driver is None:
            raise HarnessError("serialization regex assertion requires the engine driver")
        try:
            pattern = read_resource(a, base) if a.get("file") else text(a)
        except (OSError, UnicodeError) as e:
            raise HarnessError(f"cannot read serialization regex: {e}") from e
        style = ('<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">'
                 '<xsl:output method="text"/><xsl:param name="subject"/><xsl:param name="pattern"/>'
                 '<xsl:param name="flags"/><xsl:template name="entry">'
                 '<xsl:value-of select="matches($subject, $pattern, $flags)"/>'
                 '</xsl:template></xsl:stylesheet>')
        evaluated = driver.call({"stylesheet": style, "source": "", "initialTemplate": "entry",
                                 "params": {"subject": output, "pattern": pattern, "flags": a.get("flags", "")}})
        if evaluated.get("diagnostics"):
            e = evaluated["diagnostics"][0]
            raise HarnessError(f"serialization regex could not be evaluated: {e['code']}: {e['message']}")
        if evaluated.get("output") not in {"true", "false"}:
            raise HarnessError("serialization regex returned no boolean")
        equal = evaluated["output"] == "true"
        return equal, "serialization regex did not match" if not equal else ""

    if kind in {"assert-xml", "assert-serialization"}:
        encoding = a.get("encoding", "utf-8-sig") if kind == "assert-serialization" else "utf-8-sig"
        try:
            expected = (base / a.get("file")).read_text(encoding=encoding) if a.get("file") else text(a)
        except (OSError, LookupError, UnicodeError) as e:
            raise HarnessError(f"cannot read expected result: {e}") from e
        if kind == "assert-serialization":
            method = a.get("method", "xml")
            if method not in {"xml", "xml-fragment", "html", "xhtml", "text", "json", "adaptive"}:
                raise HarnessError(f"unsupported serialization assertion method: {method}")
            if a.get("ignore-prefixes") not in {"true", "1"} or method not in {"xml", "xml-fragment", "xhtml"}:
                equal = output == expected
                return equal, "serialization differs" if not equal else ""
        try:
            ignore = a.get("ignore-prefixes") in {"true", "1"}
            equal = canonical(fragment(expected), ignore) == canonical(fragment(output), ignore)
        except Exception as e:
            return False, f"XML comparison failed: {e}"
        return equal, "XML tree mismatch" if not equal else ""
    expected = text(a)
    if response.get("method") == "text":
        actual = output
    else:
        try:
            actual = string_value(fragment(output))
        except Exception as e:
            return False, f"invalid XML result: {e}"
    # The official runner (runner/assert.xsl) normalizes whitespace on both sides for every
    # assert-string-value in the XSLT catalog, whatever the attribute says.
    actual, expected = " ".join(re.findall(r"[^ \t\r\n]+", actual)), " ".join(re.findall(r"[^ \t\r\n]+", expected))
    return actual == expected, f"string mismatch: expected {expected!r}, got {actual!r}"

class Driver:
    def __init__(self, executable):
        self.process = subprocess.Popen([str(executable)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
    def call(self, request):
        self.process.stdin.write(json.dumps(request) + "\n")
        self.process.stdin.flush()
        line = self.process.stdout.readline()
        if not line:
            raise HarnessError(f"engine driver exited: {self.process.poll()}")
        return json.loads(line)
    def close(self):
        self.process.stdin.close()
        if self.process.wait() != 0:
            raise HarnessError("engine driver failed")

def run_case(case, base, registry, driver, suite_root=None):
    dependencies(case)
    result = child(case, "result")
    if result is None or not len(result):
        raise HarnessError("case has no result assertions")
    check_attrs(result, [])
    global FUNCTION_ENTRY_PENDING
    test_element = child(case, "test")
    FUNCTION_ENTRY_PENDING = test_element is not None and child(test_element, "initial-function") is not None
    for a in result:
        preflight(a)
    request = {"source": "", "params": {}, "resourceRoot": str(suite_root or base)}
    if MAX_STEPS:
        request["maxSteps"] = MAX_STEPS
    for env in children(case, "environment"):
        registry[id(env)] = env, base
        resolved = environment(env, registry)
        request.update({k: v for k, v in resolved.items() if k not in {"params", "resources", "staticParams", "packages"}})
        request.setdefault("staticParams", {}).update(resolved.get("staticParams", {}))
        request.setdefault("packages", []).extend(resolved.get("packages", []))
        request["params"].update(resolved["params"])
        request.setdefault("resources", {}).update(resolved.get("resources", {}))
    test = child(case, "test")
    if test is None:
        raise HarnessError("missing test")
    for part in test:
        kind = tag(part)
        if kind == "stylesheet" and part.get("role") == "secondary":
            check_attrs(part, ["file", "uri", "role"])
            uri = resource_uri(part, base)
            if uri is None:
                raise HarnessError("secondary stylesheet requires a URI")
            request.setdefault("resources", {})[uri] = read_resource(part, base)
        elif kind == "package" and part.get("role") != "principal":
            add_package(request, part, base)
        elif kind in {"stylesheet", "package"}:
            check_attrs(part, ["file", "uri", "role", "package-version", "name"])
            request["stylesheet"] = read_resource(part, base)
            uri = resource_uri(part, base)
            if uri:
                request["stylesheetURI"] = uri
            else:
                request.pop("stylesheetURI", None)
        elif kind == "param":
            request["params"].update(parameters([part], statics=request.setdefault("staticParams", {})))
        elif kind in {"initial-template", "initial-mode"}:
            check_attrs(part, ["name", "select"] if kind == "initial-mode" else ["name"])
            if part.get("select") is not None:
                request["initialMatchSelection"] = part.get("select")
            request["initialParams"] = parameters(part, allow_tunnel=True)
            request["initialTunnelParams"] = parameters(part, allow_tunnel=True, tunnel=True)
            if kind == "initial-template":
                request["initialTemplate"] = component_name(part)
            elif part.get("name") == "#default":
                request.pop("initialMode", None)  # whatever the stylesheet declares as its default
            elif part.get("name") == "#unnamed":
                request["initialMode"] = "#unnamed"
            else:
                request["initialMode"] = component_name(part)
        elif kind == "initial-function":
            check_attrs(part, ["name"])
            arguments = []
            for argument in part:
                if tag(argument) != "param" or argument.get("select") is None:
                    raise HarnessError("unsupported initial-function parameter")
                check_attrs(argument, ["select", "as"])
                arguments.append(argument.get("select"))
            request["initialFunction"] = {"name": component_name(part), "arguments": arguments}
        elif kind == "output":
            # Flags that describe the expected result; assertions still decide pass or fail.
            check_attrs(part, ["serialize", "well-formed", "tree"])
        else:
            raise HarnessError(f"unsupported test entry component: {kind}")
    if "stylesheet" not in request:
        raise HarnessError("no stylesheet")
    stylesheet_modules(request["stylesheet"], request.get("stylesheetURI"), suite_root or base,
                       request.setdefault("resources", {}))
    infer_initial_template(request)
    global FUNCTION_ENTRY
    FUNCTION_ENTRY = request if "initialFunction" in request else None
    response = driver.call(request)
    answers = [assertion(a, response, base, driver) for a in result]
    return ("pass", "") if all(r[0] for r in answers) else ("fail", "; ".join(r[1] for r in answers if not r[0]))

def infer_initial_template(request):
    if request.get("source") or "initialTemplate" in request or "initialFunction" in request:
        return
    try:
        stylesheet = ET.fromstring(request.get("stylesheet", ""))
    except ET.ParseError:
        return
    # A used package may supply xsl:initial-template, so a package that uses others is tried too.
    xsl_prefixes = set(re.findall(r'xmlns:([\w.-]+)="http://www.w3.org/1999/XSL/Transform"', request.get("stylesheet", "")))
    if stylesheet.findall(f".//{XSL}use-package") or any(
        template.get("name", "").partition(":")[::2][1] == "initial-template"
        and template.get("name", "").partition(":")[0] in xsl_prefixes
        for template in stylesheet.findall(f".//{XSL}template")
    ):
        request["initialTemplate"] = "Q{http://www.w3.org/1999/XSL/Transform}initial-template"

MAX_STEPS = None

def baseline_sets(baseline):
    # Keep surveyed sets that currently have no passing cases in reports too.
    return set(baseline.get("selected_sets", [case[0] for case in baseline["passing_cases"]]))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("suite", type=Path)
    parser.add_argument("--sets", default="", help="comma-separated exact test-set names")
    parser.add_argument("--case", default="", help="test-case name substring")
    parser.add_argument("--report", type=Path, default=Path("conformance-results/xslt30.json"))
    parser.add_argument("--allow-other-revision", action="store_true")
    parser.add_argument("--baseline", type=Path, help="gate only the committed passing cases; all other statuses remain reported")
    parser.add_argument("--skip-sets", default="", help="comma-separated test sets to leave out (e.g. unicode-90,regex-classes, which need >30M steps and hundreds of MB per case)")
    parser.add_argument("--max-steps", type=int, help="per-transformation step limit (driver default 1,000,000); large values can use a lot of memory")
    parser.add_argument("--skip-passing", type=Path, help="skip cases that pass in this baseline or earlier report; they are not rerun or counted")
    args = parser.parse_args()
    if args.skip_passing and args.baseline:
        parser.error("--skip-passing cannot be combined with --baseline, which must rerun the passing cases")
    skip = set()
    if args.skip_passing:
        known = json.loads(args.skip_passing.read_text())
        if "passing_cases" in known:
            skip = {tuple(c) for c in known["passing_cases"]}
        else:
            skip = {(c["set"], c["case"]) for c in known["cases"] if c["status"] == "pass"}
    baseline = json.loads(args.baseline.read_text()) if args.baseline else None
    if baseline is not None and not baseline.get("passing_cases"):
        parser.error("baseline has no passing cases")
    catalog = args.suite / "catalog.xml"
    if not catalog.is_file():
        parser.error(f"missing catalog: {catalog}")
    revision = subprocess.check_output(["git", "-C", str(args.suite), "rev-parse", "HEAD"], text=True).strip()
    dirty = subprocess.check_output(["git", "-C", str(args.suite), "status", "--porcelain"], text=True).strip()
    if dirty or revision != PIN and not args.allow_other_revision:
        parser.error(f"suite must be clean and pinned to {PIN}; got {revision}, dirty={bool(dirty)}")
    subprocess.run(["cargo", "build", "--offline", "--features", "conformance", "--example", "reference_driver"], cwd=ROOT, check=True)
    global MAX_STEPS
    MAX_STEPS = args.max_steps
    driver = Driver(ROOT / "target/debug/examples/reference_driver")
    root = parse_catalog(catalog)
    registry = {e.get("name"): (e, args.suite) for e in children(root, "environment")}
    for e in children(root, "environment"):
        registry[id(e)] = e, args.suite
    rows = []
    sets = set(filter(None, args.sets.split(",")))
    if baseline is not None and not sets:
        sets = baseline_sets(baseline)
    found = set()
    skip_sets = set(filter(None, args.skip_sets.split(',')))
    skipped = 0
    try:
        for ref in children(root, "test-set"):
            name = ref.get("name")
            if sets and name not in sets or name in skip_sets:
                continue
            found.add(name)
            path = args.suite / ref.get("file")
            test_set = parse_catalog(path)
            local = dict(registry)
            for e in children(test_set, "environment"):
                local[e.get("name")] = e, path.parent
                local[id(e)] = e, path.parent
            for case in children(test_set, "test-case"):
                if args.case not in case.get("name", ""):
                    continue
                if (name, case.get("name")) in skip:
                    skipped += 1
                    continue
                started = time.monotonic()
                try:
                    dependencies(test_set)
                    status, reason = run_case(case, path.parent, local, driver, args.suite)
                except ProfileExcluded as e:
                    status, reason = "profile_excluded", str(e)
                except (HarnessError, OSError, ET.ParseError) as e:
                    status, reason = "harness_error", str(e)
                rows.append({"set": name, "case": case.get("name"), "status": status, "reason": reason,
                             "seconds": round(time.monotonic() - started, 2)})
            print(name, dict(Counter(r["status"] for r in rows if r["set"] == name)), flush=True)
    finally:
        driver.close()
    if sets - found or not (rows or skipped):
        parser.error(f"no matching cases/sets: {sets - found}")
    counts = dict(Counter(r["status"] for r in rows))
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps({"suite_revision": revision, "counts": counts, "cases": rows}, indent=2) + "\n")
    print("Selected cases:", len(rows), counts, "report:", args.report)
    if skipped:
        print(f"Skipped {skipped} previously passing cases")
    if args.baseline:
        if baseline["suite_revision"] != revision:
            parser.error("baseline suite revision differs")
        actual = {(r["set"], r["case"]): r["status"] for r in rows}
        regressions = [case for case in baseline["passing_cases"] if actual.get(tuple(case)) != "pass"]
        print("Baseline cases:", len(baseline["passing_cases"]), "regressions/missing:", regressions)
        return int(bool(regressions))
    return int(bool(counts.get("fail") or counts.get("harness_error")))

if __name__ == "__main__":
    sys.exit(main())
