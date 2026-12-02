use rust_xslt::{Stylesheet, TransformOptions};

const SHEET: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
<xsl:template match="/"><xsl:value-of select="count(collection('c')), uri-collection('c'), sum(collection('c')/n)" separator=" "/></xsl:template></xsl:stylesheet>"#;

fn options() -> TransformOptions {
    let mut options = TransformOptions {
        resolver: Some(rust_xslt::ResourceResolver::new(|href| match href {
            "a.xml" => Ok("<n>1</n>".into()),
            "b.xml" => Ok("<n>2</n>".into()),
            _ => Err(rust_xslt::Diagnostic {
                code: "FODC0002".into(),
                message: href.into(),
                phase: "run",
                line: 0,
                column: 0,
            }),
        })),
        ..Default::default()
    };
    options
        .collections
        .insert("c".into(), vec!["a.xml".into(), "b.xml".into()]);
    options
}

#[test]
fn collection_loads_members_and_uri_collection_lists_them() {
    let out = Stylesheet::compile(SHEET)
        .unwrap()
        .transform_with_options("<d/>", &options())
        .unwrap();
    assert_eq!(out, "2 a.xml b.xml 3");
}
#[test]
fn an_unknown_collection_is_fodc0004() {
    let sheet = SHEET.replace("'c'", "'nope'");
    let error = Stylesheet::compile(&sheet)
        .unwrap()
        .transform_with_options("<d/>", &options())
        .unwrap_err();
    assert_eq!(error.code, "FODC0004");
}
