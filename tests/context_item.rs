use rust_xslt::{Stylesheet, TransformOptions};

fn sheet(templates: &str) -> String {
    format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>{templates}</xsl:stylesheet>"#
    )
}
fn run(templates: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&sheet(templates))?.transform("<doc/>")
}
fn code(templates: &str) -> String {
    match run(templates) {
        Ok(output) => panic!("expected an error, got {output:?}"),
        Err(error) => error.code,
    }
}
const CALLER: &str = r#"<xsl:template match="/"><xsl:for-each select="1 to 3"><xsl:call-template name="t"/></xsl:for-each></xsl:template>"#;

#[test]
fn a_declared_item_type_accepts_matching_context_items() {
    let t = r#"<xsl:template name="t"><xsl:context-item as="xs:integer"/><xsl:value-of select=". * 2"/></xsl:template>"#;
    assert_eq!(run(&format!("{t}{CALLER}")).unwrap(), "246");
}
#[test]
fn a_mismatching_context_item_is_a_type_error_without_coercion() {
    let t = r#"<xsl:template name="t"><xsl:context-item as="xs:string"/><xsl:value-of select="."/></xsl:template>"#;
    assert_eq!(code(&format!("{t}{CALLER}")), "XTTE0590");
    // A node is not coerced to its string value.
    let node = r#"<xsl:template name="t"><xsl:context-item as="xs:string"/>x</xsl:template><xsl:template match="/doc"><xsl:call-template name="t"/></xsl:template>"#;
    assert_eq!(code(node), "XTTE0590");
}
#[test]
fn use_required_accepts_a_supplied_context_item() {
    let t = r#"<xsl:template name="t"><xsl:context-item use="required"/>x</xsl:template><xsl:template name="main"><xsl:call-template name="t"/></xsl:template>"#;
    let options = TransformOptions {
        initial_template: Some("main".into()),
        ..TransformOptions::default()
    };
    assert_eq!(
        Stylesheet::compile(&sheet(t))
            .unwrap()
            .transform_with_options("<doc/>", &options)
            .unwrap(),
        "x"
    );
}
#[test]
fn use_absent_clears_the_focus() {
    let t = r#"<xsl:template name="t"><xsl:context-item use="absent"/><xsl:sequence select="."/></xsl:template><xsl:template match="/"><xsl:call-template name="t"/></xsl:template>"#;
    assert_eq!(code(t), "XPDY0002");
}
#[test]
fn context_item_declarations_are_validated_statically() {
    // Not the first child, nested, or in a function.
    assert_eq!(
        code(r#"<xsl:template match="/"><xsl:param name="p"/><xsl:context-item/></xsl:template>"#),
        "XTSE0010"
    );
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:variable name="v"><xsl:context-item/></xsl:variable></xsl:template>"#
        ),
        "XTSE0010"
    );
    assert_eq!(
        code(r#"<xsl:template match="/">banana<xsl:context-item/></xsl:template>"#),
        "XTSE0010"
    );
    // Bad values and attributes.
    assert_eq!(
        code(r#"<xsl:template name="t"><xsl:context-item as="xs:integer?"/></xsl:template>"#),
        "XTSE0020"
    );
    assert_eq!(
        code(r#"<xsl:template name="t"><xsl:context-item use="sometimes"/></xsl:template>"#),
        "XTSE0020"
    );
    assert_eq!(
        code(r#"<xsl:template name="t"><xsl:context-item select="3"/></xsl:template>"#),
        "XTSE0090"
    );
    assert_eq!(
        code(
            r#"<xsl:template name="t"><xsl:context-item as="xs:integer" use="absent"/></xsl:template>"#
        ),
        "XTSE3088"
    );
    // A match-only template always has an item.
    assert_eq!(
        code(r#"<xsl:template match="doc"><xsl:context-item use="absent"/></xsl:template>"#),
        "XTSE0020"
    );
}
#[test]
fn comments_and_spaces_are_allowed_in_the_declared_type() {
    let ok = r#"<xsl:template name="t"><xsl:context-item as="(: just one :) xs:integer"/><xsl:value-of select="."/></xsl:template>"#;
    assert_eq!(run(&format!("{ok}{CALLER}")).unwrap(), "123");
    let kind =
        r#"<xsl:template match="/doc"><xsl:context-item as="element ( doc )"/>ok</xsl:template>"#;
    assert_eq!(run(kind).unwrap(), "ok");
}

fn global(decl: &str, source: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>{decl}
        <xsl:variable name="v" select="exists(.)"/><xsl:template match="/"><xsl:value-of select="$v"/></xsl:template></xsl:stylesheet>"#
    ))?
    .transform(source)
}
#[test]
fn global_context_item_declarations_are_checked() {
    assert_eq!(
        global(r#"<xsl:global-context-item as="document-node()"/>"#, "<r/>").unwrap(),
        "true"
    );
    assert_eq!(
        global(r#"<xsl:global-context-item as="element()"/>"#, "<r/>")
            .unwrap_err()
            .code,
        "XTTE0590"
    );
    assert_eq!(
        global(r#"<xsl:global-context-item use="absent"/>"#, "<r/>")
            .unwrap_err()
            .code,
        "XPDY0002"
    );
    assert_eq!(
        global(
            r#"<xsl:global-context-item use="absent" as="item()"/>"#,
            "<r/>"
        )
        .unwrap_err()
        .code,
        "XTSE3089"
    );
    assert_eq!(
        global(
            r#"<xsl:global-context-item/><xsl:global-context-item/>"#,
            "<r/>"
        )
        .unwrap_err()
        .code,
        "XTSE3087"
    );
}
