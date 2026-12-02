use rust_xslt::Stylesheet;

fn run(method: &str, body: &str) -> String {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="{method}" omit-xml-declaration="yes"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    ))
    .unwrap()
    .transform("<r/>")
    .unwrap()
}

#[test]
fn value_of_and_text_can_disable_output_escaping() {
    assert_eq!(
        run(
            "xml",
            r#"<a><xsl:value-of select="'&lt;b/>'" disable-output-escaping="yes"/></a>"#
        ),
        "<a><b/></a>"
    );
    assert_eq!(
        run(
            "xml",
            r#"<a><xsl:text disable-output-escaping="yes">&amp;lt;</xsl:text></a>"#
        ),
        "<a>&lt;</a>"
    );
    // Without the attribute the text is escaped as usual, and "no" is the same.
    assert_eq!(
        run("xml", r#"<a><xsl:value-of select="'&lt;b/>'"/></a>"#),
        "<a>&lt;b/&gt;</a>"
    );
    assert_eq!(
        run(
            "xml",
            r#"<a><xsl:value-of select="'&lt;b/>'" disable-output-escaping="no"/></a>"#
        ),
        "<a>&lt;b/&gt;</a>"
    );
}
#[test]
fn disabling_output_escaping_does_not_leak_into_following_text() {
    assert_eq!(
        run(
            "xml",
            r#"<a><xsl:value-of select="'&lt;'" disable-output-escaping="yes"/><xsl:value-of select="'&lt;'"/></a>"#
        ),
        "<a><&lt;</a>"
    );
}
#[test]
fn disable_output_escaping_is_ignored_in_temporary_trees() {
    let got = run(
        "xml",
        r#"<xsl:variable name="v"><xsl:value-of select="'&lt;'" disable-output-escaping="yes"/></xsl:variable><a><xsl:value-of select="$v"/></a>"#,
    );
    assert_eq!(got, "<a>&lt;</a>");
}
