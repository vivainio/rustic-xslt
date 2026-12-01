use rust_xslt::Stylesheet;

fn run(expr: &str) -> Result<String, rust_xslt::Diagnostic> {
    let expr = expr
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>
        <xsl:template match="/"><xsl:sequence select="{expr}"/></xsl:template></xsl:stylesheet>"#
    ))?
    .transform(r#"<r xmlns:p="urn:p"><p:a x="1 &amp; 2">t&lt;u</p:a><b/></r>"#)
}
fn check(cases: &[(&str, &str)]) {
    for (expr, expected) in cases {
        assert_eq!(run(expr).unwrap(), *expected, "{expr}");
    }
}

#[test]
fn xml_is_the_default_method_for_nodes_and_atomic_values() {
    check(&[
        // An element is serialized with its in-scope namespaces.
        ("serialize(/r/*[2])", r#"<b xmlns:p="urn:p"/>"#),
        (
            "serialize(/r/*[1])",
            r#"<p:a xmlns:p="urn:p" x="1 &amp; 2">t&lt;u</p:a>"#,
        ),
        ("serialize((1, 'a<b', 2.5))", "1 a&lt;b 2.5"),
        ("serialize(())", ""),
        (
            "serialize(/r/*[2], map{'method':'xml'})",
            r#"<b xmlns:p="urn:p"/>"#,
        ),
    ]);
}
#[test]
fn text_method_joins_string_values() {
    check(&[
        ("serialize(/r/*[1], map{'method':'text'})", "t<u"),
        ("serialize((1, 2, 3), map{'method':'text'})", "1 2 3"),
    ]);
}
#[test]
fn json_method_writes_maps_arrays_and_atomic_values() {
    check(&[
        (
            "serialize(map{'a':1, 'b':[true(), 'x/y'], 'c':()}, map{'method':'json'})",
            r#"{"a":1,"b":[true,"x/y"],"c":null}"#,
        ),
        (
            r#"serialize('q"uote', map{'method':'json'})"#,
            r#""q\"uote""#,
        ),
        ("serialize((), map{'method':'json'})", ""),
    ]);
}
#[test]
fn serialization_errors_have_their_codes() {
    let code = |expr: &str| run(expr).unwrap_err().code;
    assert_eq!(code("serialize(/r/*[1]/@x)"), "SENR0001");
    assert_eq!(code("serialize((1, 2), map{'method':'json'})"), "SERE0023");
    assert_eq!(
        code("serialize(xs:double('NaN'), map{'method':'json'})"),
        "SERE0020"
    );
    assert_eq!(code("serialize(1, map{'method':'nonsense'})"), "SEPM0016");
    assert_eq!(code("serialize(1, map{'method':1})"), "XPTY0004");
}

#[test]
fn parse_xml_builds_a_document_and_rejects_bad_input() {
    check(&[
        ("parse-xml('<a><b>x</b></a>')/a/b/string()", "x"),
        ("parse-xml('<a/>') instance of document-node()", "true"),
        ("empty(parse-xml(()))", "true"),
        (
            "serialize(parse-xml('<a x=\"1\"><b/></a>'))",
            "<a x=\"1\"><b/></a>",
        ),
    ]);
    let code = |expr: &str| run(expr).unwrap_err().code;
    assert_eq!(code("parse-xml('<a>')"), "FODC0006");
    assert_eq!(code("parse-xml('not xml')"), "FODC0006");
}
