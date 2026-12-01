use rust_xslt::Stylesheet;
fn run(expr: &str) -> Result<String, rust_xslt::Diagnostic> {
    let expr = expr
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>
    <xsl:template match="/"><xsl:sequence select="{expr}"/></xsl:template></xsl:stylesheet>"#))?
    .transform(r#"<root xmlns:p="urn:p" a="1"><p:b id="x">text<!--c--><?pi d?></p:b><c/></root>"#)
}
fn check(cases: &[(&str, &str)]) {
    for (expr, expected) in cases {
        assert_eq!(run(expr).unwrap(), *expected, "{expr}");
    }
}
#[test]
fn copy_of_creates_new_parentless_deep_copies() {
    check(&[
        ("let $n := /root/*[1] return copy-of($n) is $n", "false"),
        ("empty(copy-of(/root/*[1])/parent::node())", "true"),
        ("deep-equal(copy-of(/root), /root)", "true"),
        ("copy-of(/root/*[1])/string()", "text"),
        ("namespace-uri(copy-of(/root/*[1]))", "urn:p"),
        ("count(copy-of(/root/*[1])/node())", "3"),
        ("copy-of(/) instance of document-node()", "true"),
        ("copy-of(/root/@a) instance of attribute()", "true"),
        ("empty(copy-of(/root/@a)/..)", "true"),
        ("copy-of((1, 'x'))", "1 x"),
        ("empty(copy-of(()))", "true"),
        ("/root/c/copy-of()/name()", "c"),
    ]);
}
#[test]
fn copy_of_keeps_in_scope_namespaces_outside_the_original_tree() {
    check(&[
        ("count(in-scope-prefixes(copy-of(/root/*[1])))", "2"),
        (
            "namespace-uri-for-prefix('p', copy-of(/root/*[1]))",
            "urn:p",
        ),
    ]);
}
#[test]
fn snapshot_keeps_ancestors_but_not_siblings() {
    check(&[
        (
            "let $s := snapshot(/root/*[1]) return $s/parent::root/@a/string()",
            "1",
        ),
        (
            "let $s := snapshot(/root/*[1]) return count($s/parent::root/*)",
            "1",
        ),
        (
            "let $s := snapshot(/root/*[1]) return $s is /root/*[1]",
            "false",
        ),
        ("snapshot(/root/@a)/../name()", "root"),
        ("snapshot(/) instance of document-node()", "true"),
    ]);
}
#[test]
fn available_system_properties_lists_supported_names() {
    check(&[(
        "available-system-properties() = QName('http://www.w3.org/1999/XSL/Transform', 'version')",
        "true",
    )]);
}
