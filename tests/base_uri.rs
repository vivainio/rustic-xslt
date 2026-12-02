#[test]
fn temporary_trees_take_the_static_base_uri_of_their_variable() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xml:base="http://a.example/dir/"><xsl:output method="text"/>
        <xsl:variable name="g" xml:base="http://g.example/"><x/></xsl:variable>
        <xsl:template match="/"><xsl:variable name="l" xml:base="sub/"><y/></xsl:variable><xsl:value-of select="base-uri($g), base-uri($l), base-uri($l/y), count(namespace::*) ge 0" separator=" "/></xsl:template></xsl:stylesheet>"#;
    let out = rust_xslt::Stylesheet::compile(sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert_eq!(
        out,
        "http://g.example/ http://a.example/dir/sub/ http://a.example/dir/sub/ true"
    );
}
