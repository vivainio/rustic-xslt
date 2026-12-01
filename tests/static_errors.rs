use rust_xslt::Stylesheet;

fn code(sheet_body: &str) -> String {
    match Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{sheet_body}</xsl:stylesheet>"#
    )) {
        Ok(_) => panic!("expected a static error"),
        Err(error) => error.code,
    }
}
fn code_with_head(head: &str, body: &str) -> String {
    match Stylesheet::compile(&format!(
        r#"<xsl:stylesheet {head} xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:stylesheet>"#
    )) {
        Ok(_) => panic!("expected a static error"),
        Err(error) => error.code,
    }
}

#[test]
fn the_version_attribute_has_distinct_error_codes() {
    assert_eq!(code_with_head("", "<xsl:template match='/'/>"), "XTSE0010");
    assert_eq!(code_with_head(r#"version="2.0e3""#, ""), "XTSE0110");
    assert_eq!(code_with_head(r#"version="'2.0'""#, ""), "XTSE0110");
    assert_eq!(code_with_head(r#"version="0.5""#, ""), "XTSE0010");
}
#[test]
fn unknown_attributes_and_misplaced_content_use_the_specific_codes() {
    // An attribute the element does not allow.
    assert_eq!(
        code(r#"<xsl:template match="/"><xsl:apply-templates name="x"/></xsl:template>"#),
        "XTSE0090"
    );
    // A missing required attribute wins over an unknown one.
    assert_eq!(code(r#"<xsl:include iref="x.xsl"/>"#), "XTSE0010");
    // Content in an element that must be empty.
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:apply-templates>text</xsl:apply-templates></xsl:template>"#
        ),
        "XTSE0010"
    );
    assert_eq!(
        code(r#"<xsl:variable name="v" select="1">text</xsl:variable>"#),
        "XTSE0620"
    );
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:iterate select="1"><xsl:break select="1"><xsl:sequence select="2"/></xsl:break></xsl:iterate></xsl:template>"#
        ),
        "XTSE3125"
    );
    // A sort key after with-param content is fine, but not after a body instruction.
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:for-each select="1">x<xsl:sort select="."/></xsl:for-each></xsl:template>"#
        ),
        "XTSE0010"
    );
}
