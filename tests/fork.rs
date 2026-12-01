use rust_xslt::Stylesheet;

fn run(body: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
        <xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    ))?
    .transform("<r><a>1</a><a>2</a><b>x</b></r>")
}

#[test]
fn fork_concatenates_its_branches_over_the_same_focus() {
    assert_eq!(
        run(r#"<xsl:for-each select="r"><xsl:fork><xsl:sequence select="string-join(a, ',')"/><xsl:sequence select="'|'"/><xsl:sequence select="string(b)"/></xsl:fork></xsl:for-each>"#).unwrap(),
        "1,2 | x"
    );
}
#[test]
fn fork_branches_may_group() {
    assert_eq!(
        run(r#"<xsl:for-each select="r"><xsl:fork><xsl:for-each-group select="a" group-by="'k'"><xsl:value-of select="count(current-group())"/></xsl:for-each-group><xsl:sequence select="'!'"/></xsl:fork></xsl:for-each>"#).unwrap(),
        "2!"
    );
}
#[test]
fn fork_rejects_other_content() {
    assert_eq!(
        run(r#"<xsl:fork><xsl:value-of select="1"/></xsl:fork>"#)
            .unwrap_err()
            .code,
        "XTSE0010"
    );
    assert_eq!(
        run(r#"<xsl:fork>text<xsl:sequence select="1"/></xsl:fork>"#)
            .unwrap_err()
            .code,
        "XTSE0010"
    );
}
