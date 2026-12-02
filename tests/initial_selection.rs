use rust_xslt::{Stylesheet, TransformOptions};

const SHEET: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:text>doc;</xsl:text></xsl:template>
  <xsl:template match="item">[<xsl:value-of select="."/>]</xsl:template>
  <xsl:template match="xs:integer" mode="m">int(<xsl:value-of select="."/>)</xsl:template>
  <xsl:template match=".[. instance of xs:integer]" mode="m" priority="2">int(<xsl:value-of select="."/>)</xsl:template>
</xsl:stylesheet>"#;

fn run(
    source: &str,
    selection: Option<&str>,
    mode: Option<&str>,
) -> Result<String, rust_xslt::Diagnostic> {
    let options = TransformOptions {
        initial_match_selection: selection.map(str::to_owned),
        initial_mode: mode.map(str::to_owned),
        ..Default::default()
    };
    Stylesheet::compile(SHEET)?.transform_with_options(source, &options)
}

#[test]
fn without_a_selection_templates_apply_to_the_source_document() {
    assert_eq!(run("<r><item>a</item></r>", None, None).unwrap(), "doc;");
}
#[test]
fn a_selection_replaces_the_source_document_as_the_start() {
    assert_eq!(
        run("<r><item>a</item><item>b</item></r>", Some("/r/item"), None).unwrap(),
        "[a][b]"
    );
}
#[test]
fn a_selection_may_be_atomic_and_needs_no_source() {
    assert_eq!(
        run("", Some("1 to 3"), Some("m")).unwrap(),
        "int(1)int(2)int(3)"
    );
}
