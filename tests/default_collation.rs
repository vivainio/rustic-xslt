use rust_xslt::Stylesheet;

const CI: &str = "http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive";

fn run(attrs: &str, body: &str) -> String {
    let sheet = format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" {attrs}><xsl:output method="text"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    );
    Stylesheet::compile(&sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap()
}

#[test]
fn comparisons_and_functions_use_the_declared_default() {
    let body =
        r#"<xsl:value-of select="('a' = 'A', contains('Hello', 'ELL'), compare('a','A'))"/>"#;
    assert_eq!(run("", body), "false false 1");
    assert_eq!(
        run(&format!(r#"default-collation="{CI}""#), body),
        "true true 0"
    );
}
#[test]
fn the_nearest_declaration_wins_and_unknown_uris_are_skipped() {
    let body = format!(
        r#"<xsl:value-of select="'a' = 'A'" default-collation="http://nope.example {CI}"/>-<xsl:value-of select="default-collation()"/>"#
    );
    assert_eq!(
        run("", &body),
        format!(
            "true-{}",
            "http://www.w3.org/2005/xpath-functions/collation/codepoint"
        )
    );
}
#[test]
fn grouping_and_sorting_follow_the_default() {
    let body = format!(
        r#"<xsl:for-each-group select="('a','A','b')" group-by="." default-collation="{CI}">[<xsl:value-of select="current-group()" separator=""/>]</xsl:for-each-group>"#
    );
    assert_eq!(run("", &body), "[aA][b]");
}
#[test]
fn stylesheet_functions_do_not_inherit_the_callers_collation() {
    let sheet = format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:f="urn:f"><xsl:output method="text"/>
        <xsl:function name="f:eq"><xsl:param name="a"/><xsl:sequence select="$a = 'A'"/></xsl:function>
        <xsl:template match="/"><xsl:value-of select="f:eq('a')" default-collation="{CI}"/></xsl:template></xsl:stylesheet>"#
    );
    assert_eq!(
        Stylesheet::compile(&sheet)
            .unwrap()
            .transform("<d/>")
            .unwrap(),
        "false"
    );
}

#[test]
fn a_default_collation_without_a_recognised_uri_is_a_static_error() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" default-collation="mailto:nowhere"/>"#;
    assert_eq!(Stylesheet::compile(sheet).unwrap_err().code, "XTSE0125");
}
#[test]
fn a_default_namespace_cannot_be_declared_on_an_element_in_no_namespace() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><e><xsl:namespace name="">urn:x</xsl:namespace></e></xsl:template></xsl:stylesheet>"#;
    let error = Stylesheet::compile(sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap_err();
    assert_eq!(error.code, "XTDE0440");
}
