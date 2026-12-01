use rust_xslt::{Diagnostic, ResourceResolver, Stylesheet, TransformOptions};

const INNER: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="xml" omit-xml-declaration="yes"/>
  <xsl:param name="greeting" select="'hello'"/>
  <xsl:param name="mode" static="yes" select="'plain'"/>
  <xsl:template match="/">
    <out mode="{$mode}"><xsl:value-of select="$greeting"/>:<xsl:value-of select="count(//item)"/></out>
  </xsl:template>
</xsl:stylesheet>"#;

fn run(body: &str) -> Result<String, Diagnostic> {
    let sheet = format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:map="http://www.w3.org/2005/xpath-functions/map"><xsl:output method="text"/>
        <xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    );
    let options = TransformOptions {
        resolver: Some(ResourceResolver::new(|uri| {
            if uri == "file:///work/inner.xsl" {
                Ok(INNER.to_owned())
            } else {
                Err(Diagnostic {
                    code: "FODC0002".into(),
                    message: format!("missing {uri}"),
                    phase: "run",
                    line: 0,
                    column: 0,
                })
            }
        })),
        ..TransformOptions::default()
    };
    Stylesheet::compile_with_base_uri(&sheet, "file:///work/main.xsl")?
        .transform_with_options("<r><item/><item/><item/></r>", &options)
}

#[test]
fn transform_runs_a_stylesheet_on_a_source_node() {
    assert_eq!(
        run(r#"<xsl:value-of select="serialize(transform(map{'stylesheet-location':'inner.xsl','source-node':/})?output)"/>"#).unwrap(),
        r#"<out mode="plain">hello:3</out>"#
    );
}
#[test]
fn parameters_static_parameters_and_serialized_delivery_are_supported() {
    assert_eq!(
        run(r#"<xsl:value-of select="transform(map{
            'stylesheet-location':'inner.xsl', 'source-node':/,
            'stylesheet-params': map{'greeting':'hi'},
            'static-params': map{'mode':'fast'},
            'delivery-format': 'serialized'})?output"/>"#)
        .unwrap(),
        r#"<out mode="fast">hi:3</out>"#
    );
}
#[test]
fn a_stylesheet_may_be_supplied_as_text_and_sequence_parameters_are_passed() {
    let text = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:param name="items"/><xsl:template match="/"><xsl:value-of select="count($items)"/></xsl:template></xsl:stylesheet>"#;
    let body = format!(
        r#"<xsl:value-of select="transform(map{{'stylesheet-text': '{}', 'source-node': /, 'stylesheet-params': map{{'items': (1, 2, 3)}}, 'delivery-format': 'serialized'}})?output"/>"#,
        text.replace('\'', "''")
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('"', "&quot;")
    );
    assert_eq!(run(&body).unwrap(), "3");
}
#[test]
fn transform_reports_unusable_requests() {
    let code = |body: &str| run(body).unwrap_err().code;
    assert_eq!(
        code(r#"<xsl:value-of select="transform(map{'source-node':/})"/>"#),
        "FOXT0002"
    );
    assert_eq!(
        code(
            r#"<xsl:value-of select="transform(map{'stylesheet-location':'missing.xsl','source-node':/})"/>"#
        ),
        "FOXT0002"
    );
    assert_eq!(
        code(r#"<xsl:value-of select="transform(map{'stylesheet-location':'inner.xsl'})"/>"#),
        "FOXT0002"
    );
}
