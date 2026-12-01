use rust_xslt::{Diagnostic, ResourceResolver, Stylesheet, TransformOptions};

fn options() -> TransformOptions {
    TransformOptions {
        resolver: Some(ResourceResolver::new(|uri| match uri {
            "file:///data/a.xml" => Ok("<a><b>1</b><b>2</b></a>".into()),
            "file:///data/sub/c.xml" => Ok("<c>deep</c>".into()),
            _ => Err(Diagnostic {
                code: "FODC0002".into(),
                message: format!("missing {uri}"),
                phase: "run",
                line: 0,
                column: 0,
            }),
        })),
        ..TransformOptions::default()
    }
}
fn run(body: &str) -> Result<String, Diagnostic> {
    Stylesheet::compile_with_base_uri(
        &format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
            <xsl:param name="name" select="'a.xml'"/>
            <xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
        ),
        "file:///data/main.xsl",
    )?
    .transform_with_options("<r/>", &options())
}

#[test]
fn source_document_runs_its_body_on_the_loaded_document() {
    assert_eq!(
        run(r#"<xsl:source-document href="a.xml"><xsl:value-of select="count(//b)"/></xsl:source-document>"#).unwrap(),
        "2"
    );
}
#[test]
fn the_href_is_an_attribute_value_template_resolved_against_the_stylesheet() {
    assert_eq!(
        run(r#"<xsl:source-document href="{$name}"><xsl:value-of select="sum(//b)"/></xsl:source-document>"#).unwrap(),
        "3"
    );
    assert_eq!(
        run(r#"<xsl:source-document href="sub/c.xml" streamable="no"><xsl:value-of select="."/></xsl:source-document>"#).unwrap(),
        "deep"
    );
}
#[test]
fn an_unavailable_document_is_a_dynamic_error_and_attributes_are_checked() {
    assert_eq!(
        run(r#"<xsl:source-document href="nope.xml"/>"#)
            .unwrap_err()
            .code,
        "FODC0002"
    );
    assert_eq!(
        run(r#"<xsl:source-document/>"#).unwrap_err().code,
        "XTSE0010"
    );
}
