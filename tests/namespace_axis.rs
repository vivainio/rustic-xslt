use rust_xslt::Stylesheet;
fn run(expr: &str) -> Result<String, rust_xslt::Diagnostic> {
    let expr = expr
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>
    <xsl:template match="/"><xsl:sequence select="{expr}"/></xsl:template></xsl:stylesheet>"#))?
    .transform(r#"<root xmlns="urn:d" xmlns:p="urn:p" a="1"><p:b xmlns:q="urn:q" xmlns:p="urn:p2"/><c xmlns=""/></root>"#)
}
fn check(cases: &[(&str, &str)]) {
    for (expr, expected) in cases {
        assert_eq!(run(expr).unwrap(), *expected, "{expr}");
    }
}
#[test]
fn the_namespace_axis_selects_in_scope_namespace_nodes() {
    check(&[
        // xml, the default namespace and p.
        ("count(/*/namespace::*)", "3"),
        ("string(/*/namespace::p)", "urn:p"),
        (
            "string(/*/namespace::xml)",
            "http://www.w3.org/XML/1998/namespace",
        ),
        ("count(/*/namespace::node())", "3"),
        ("count(/*/namespace::namespace-node())", "3"),
        // The child redeclares p and adds q.
        ("string(/*/*[1]/namespace::p)", "urn:p2"),
        ("string(/*/*[1]/namespace::q)", "urn:q"),
        // xmlns="" removes the default namespace node: only xml and p remain.
        ("count(/*/*[2]/namespace::*)", "2"),
        ("empty(/*/*[2]/namespace::*[name() = ''])", "true"),
    ]);
}
#[test]
fn namespace_nodes_have_names_values_parents_and_identity() {
    check(&[
        ("name(/*/namespace::p)", "p"),
        ("local-name(/*/namespace::p)", "p"),
        ("name(/*/namespace::*[. = 'urn:d'])", ""),
        ("empty(node-name(/*/namespace::*[. = 'urn:d']))", "true"),
        ("/*/namespace::p/.. is /*", "true"),
        ("/*/namespace::p is /*/namespace::p", "true"),
        ("/*/namespace::p is /*/*[1]/namespace::p", "false"),
        ("/*/namespace::p instance of namespace-node()", "true"),
        ("/*/namespace::p instance of attribute()", "false"),
        ("/*/namespace::p instance of node()", "true"),
        ("empty(/*/namespace::p/node())", "true"),
        ("empty(/*/namespace::p/@*)", "true"),
    ]);
}
#[test]
fn namespace_nodes_follow_the_element_and_precede_its_attributes() {
    check(&[
        ("/* << /*/namespace::p", "true"),
        ("/*/namespace::p << /*/@a", "true"),
        ("/*/@a << /*/*[1]", "true"),
        ("count(/*/namespace::* | /*/namespace::p)", "3"),
        ("/*/namespace::p/ancestor::*/name()", "root"),
    ]);
}
#[test]
fn namespace_nodes_can_be_copied_and_snapshotted() {
    check(&[
        ("empty(copy-of(/*/namespace::p)/..)", "true"),
        ("string(copy-of(/*/namespace::p))", "urn:p"),
        ("string(snapshot(/*/namespace::p))", "urn:p"),
        ("snapshot(/*/namespace::p)/../name()", "root"),
    ]);
}

#[test]
fn xsl_namespace_can_build_standalone_namespace_nodes() {
    let source = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
        <xsl:variable name="ns" as="namespace-node()*"><xsl:namespace name="db" select="'urn:d'"/><xsl:namespace name="xl" select="'urn:x'"/></xsl:variable>
        <xsl:template match="/"><xsl:value-of select="count($ns), $ns/string(), name($ns[1]), empty($ns[1]/..)" separator="|"/></xsl:template>
    </xsl:stylesheet>"#;
    assert_eq!(
        Stylesheet::compile(source)
            .unwrap()
            .transform("<r/>")
            .unwrap(),
        "2|urn:d|urn:x|db|true"
    );
}

#[test]
fn copying_namespace_nodes_into_an_element_declares_them() {
    let source = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="xml" omit-xml-declaration="yes"/>
        <xsl:template match="/"><out><xsl:copy-of select="/*/namespace::p"/></out></xsl:template>
    </xsl:stylesheet>"#;
    assert_eq!(
        Stylesheet::compile(source)
            .unwrap()
            .transform(r#"<r xmlns:p="urn:p"/>"#)
            .unwrap(),
        r#"<out xmlns:p="urn:p"></out>"#
    );
}

#[test]
fn a_namespace_node_clashing_with_the_element_prefix_renames_the_element_prefix() {
    let run = |element: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="xml" omit-xml-declaration="yes"/><xsl:template match="/">{element}</xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
        .transform("<r/>")
    };
    // Excluding the literal declaration leaves only the implied binding, so fixup renames it.
    let fixed = run(r#"<p:item xmlns:p="urn:p" xsl:exclude-result-prefixes="p"><xsl:namespace name="p">urn:q</xsl:namespace></p:item>"#).unwrap();
    assert!(
        fixed.contains(r#"xmlns:p="urn:q""#) && fixed.contains(r#"="urn:p""#),
        "{fixed}"
    );
    assert!(!fixed.starts_with("<p:item"), "{fixed}");
    // Two namespace nodes for one prefix remain an error.
    let clash =
        run(r#"<p:item xmlns:p="urn:p"><xsl:namespace name="p">urn:q</xsl:namespace></p:item>"#);
    assert_eq!(clash.unwrap_err().code, "XTDE0430");
}
