use rust_xslt::Stylesheet;
fn run(expr: &str) -> Result<String, rust_xslt::Diagnostic> {
    let expr = expr
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:j="http://www.w3.org/2005/xpath-functions"><xsl:output method="text"/>
    <xsl:template match="/"><xsl:sequence select="{expr}"/></xsl:template></xsl:stylesheet>"#))?
    .transform("<r/>")
}
fn check(cases: &[(&str, &str)]) {
    for (expr, expected) in cases {
        assert_eq!(run(expr).unwrap(), *expected, "{expr}");
    }
}
/// Run `xml-to-json` over a literal XSLT-constructed tree.
fn tree_code(tree: &str) -> String {
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:j="http://www.w3.org/2005/xpath-functions"><xsl:output method="text"/>
    <xsl:template match="/"><xsl:variable name="t">{tree}</xsl:variable><xsl:sequence select="xml-to-json($t)"/></xsl:template></xsl:stylesheet>"#))
    .and_then(|s| s.transform("<r/>"))
    .unwrap_err()
    .code
}
fn code(expr: &str) -> String {
    run(expr).unwrap_err().code
}
#[test]
fn json_to_xml_builds_the_functions_namespace_tree() {
    check(&[
        (
            "string(json-to-xml('{\"a\":[1,true,null,\"x\"]}')/j:map/j:array/@key)",
            "a",
        ),
        (
            "count(json-to-xml('{\"a\":[1,true,null,\"x\"]}')//j:array/*)",
            "4",
        ),
        (
            "json-to-xml('[1.50, -0, 1e2]')//j:number/string()",
            "1.5 -0 100",
        ),
        ("string(json-to-xml('\"a<b&c\"')/j:string)", "a<b&c"),
        ("json-to-xml('{\"k\":1,\"k\":2}')//j:number/string()", "1"),
        (
            "count(json-to-xml('{\"k\":1,\"k\":2}', map{'duplicates':'retain'})//j:number)",
            "2",
        ),
        ("empty(json-to-xml(()))", "true"),
    ]);
}
#[test]
fn json_to_xml_reports_errors() {
    assert_eq!(code("json-to-xml('{')"), "FOJS0001");
    assert_eq!(code("json-to-xml('[1,]')"), "FOJS0001");
    assert_eq!(
        code("json-to-xml('{\"k\":1,\"k\":2}', map{'duplicates':'reject'})"),
        "FOJS0003"
    );
    assert_eq!(
        code("json-to-xml('1', map{'duplicates':'nonsense'})"),
        "FOJS0005"
    );
    assert_eq!(code("json-to-xml('1', map{'liberal':'yes'})"), "XPTY0004");
    assert_eq!(code("json-to-xml('1', map{'fallback':1})"), "XPTY0004");
}
#[test]
fn json_to_xml_escape_option_keeps_only_needed_escapes() {
    check(&[
        (
            "json-to-xml('\"a\\\"b\"', map{'escape':true()})/j:string/@escaped => empty()",
            "true",
        ),
        (
            "json-to-xml('\"a\\nb\"', map{'escape':true()})/j:string/@escaped/string()",
            "true",
        ),
    ]);
}
#[test]
fn xml_to_json_round_trips_and_escapes() {
    check(&[
        (
            "xml-to-json(json-to-xml('{\"a\":[1,true,null,\"x\"]}'))",
            "{\"a\":[1,true,null,\"x\"]}",
        ),
        ("xml-to-json(json-to-xml('\"a/b\"'))", "\"a\\/b\""),
        ("xml-to-json(json-to-xml('[]'))", "[]"),
        ("xml-to-json(json-to-xml('{}'))", "{}"),
        (
            "replace(xml-to-json(json-to-xml('{\"a\":1}'), map{'indent':true()}), '\\s', '')",
            "{\"a\":1}",
        ),
        ("empty(xml-to-json(()))", "true"),
    ]);
}
#[test]
fn xml_to_json_rejects_invalid_trees() {
    assert_eq!(tree_code("<x/>"), "FOJS0006");
    assert_eq!(tree_code("<j:number>NaN</j:number>"), "FOJS0006");
    assert_eq!(tree_code("<j:boolean>maybe</j:boolean>"), "FOJS0006");
    assert_eq!(tree_code("<j:map><j:null/></j:map>"), "FOJS0006");
    assert_eq!(
        tree_code("<j:map><j:null key='a'/><j:null key='a'/></j:map>"),
        "FOJS0006"
    );
    assert_eq!(
        tree_code("<j:map><j:null key='1'/><j:null key='\\u0031' escaped-key='true'/></j:map>"),
        "FOJS0006"
    );
    assert_eq!(
        tree_code("<j:string escaped='true'>\\Q</j:string>"),
        "FOJS0007"
    );
    assert_eq!(code("xml-to-json(1)"), "XPTY0004");
}
