use rust_xslt::{Stylesheet, TransformOptions};

const SHEET: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:f="urn:f" xmlns:xs="http://www.w3.org/2001/XMLSchema">
<xsl:output method="text"/>
<xsl:function name="f:add" visibility="public"><xsl:param name="a"/><xsl:param name="b"/><xsl:sequence select="$a + $b"/></xsl:function>
<xsl:function name="f:hidden"><xsl:param name="a"/><xsl:sequence select="$a"/></xsl:function>
</xsl:stylesheet>"#;

fn call(name: &str, arguments: &[&str]) -> Result<String, rust_xslt::Diagnostic> {
    let options = TransformOptions {
        initial_function: Some((
            name.into(),
            arguments.iter().map(|a| a.to_string()).collect(),
        )),
        ..Default::default()
    };
    Stylesheet::compile(SHEET)?.transform_with_options("", &options)
}

#[test]
fn a_public_function_is_the_entry_point() {
    assert_eq!(call("Q{urn:f}add", &["1", "2"]).unwrap(), "3");
}
#[test]
fn unknown_private_and_wrong_arity_functions_are_not_entry_points() {
    for (name, args) in [
        ("Q{urn:f}missing", vec!["1"]),
        ("Q{urn:f}hidden", vec!["1"]),
        ("Q{urn:f}add", vec!["1"]),
    ] {
        assert_eq!(call(name, &args).unwrap_err().code, "XTDE0041");
    }
}
