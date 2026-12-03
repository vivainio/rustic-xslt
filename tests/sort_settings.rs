use rust_xslt::Stylesheet;
fn run(sort: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:param name="dir" select="'descending'"/><xsl:param name="kind" select="'number'"/><xsl:template match="/"><xsl:for-each select="r/i">{sort}<xsl:value-of select="."/>,</xsl:for-each></xsl:template></xsl:stylesheet>"#))?
        .transform("<r><i>10</i><i>9</i><i>b</i><i>B</i><i>a</i><i>2</i></r>")
}
#[test]
fn sort_settings_may_be_attribute_value_templates() {
    assert_eq!(
        run(r#"<xsl:sort select="." data-type="number" order="{$dir}"/>"#).unwrap(),
        "10,9,2,b,B,a,"
    );
    assert_eq!(
        run(r#"<xsl:sort select="number(.)" data-type="{$kind}" order="descending"/>"#).unwrap(),
        "10,9,2,b,B,a,"
    );
    assert_eq!(
        run(r#"<xsl:sort select="." order="{'asc' || 'ending'}"/>"#).unwrap(),
        "10,2,9,B,a,b,"
    );
    assert_eq!(
        run(r#"<xsl:sort select="." case-order="{'upper-first'}"/>"#).unwrap(),
        "10,2,9,a,B,b,"
    );
    assert_eq!(
        run(r#"<xsl:sort select="." order="{'sideways'}"/>"#)
            .unwrap_err()
            .code,
        "XTDE0030"
    );
}
#[test]
fn sort_collations_lang_and_stable_are_accepted() {
    assert_eq!(
        run(r#"<xsl:sort select="." collation="http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive" lang="en" stable="yes"/>"#).unwrap(),
        "10,2,9,a,b,B,"
    );
    assert_eq!(
        run(r#"<xsl:sort select="." collation="http://www.w3.org/2013/collation/UCA?strength=primary"/>"#).unwrap(),
        "10,2,9,a,b,B,"
    );
    assert!(run(r#"<xsl:sort select="." collation="urn:unknown"/>"#).is_err());
    assert!(run(r#"<xsl:sort select="." collation="{'urn:unknown'}"/>"#).is_err());
}

#[test]
fn stable_is_a_checked_boolean_avt_on_the_first_key_only() {
    for value in ["yes", "no", "true", "false", "1", "0", "{'yes'}", "{'no'}"] {
        assert_eq!(
            run(&format!(r#"<xsl:sort select="'same'" stable="{value}"/>"#)).unwrap(),
            "10,9,b,B,a,2,"
        );
    }
    assert_eq!(
        run(r#"<xsl:sort stable="maybe"/>"#).unwrap_err().code,
        "XTSE0020"
    );
    assert_eq!(
        run(r#"<xsl:sort stable="{'maybe'}"/>"#).unwrap_err().code,
        "XTDE0030"
    );
    for value in ["yes", "no", "{'yes'}"] {
        assert_eq!(
            run(&format!(r#"<xsl:sort/><xsl:sort stable="{value}"/>"#))
                .unwrap_err()
                .code,
            "XTSE1017"
        );
    }
    assert_eq!(
        run(r#"<xsl:sort stable="{$missing}"/>"#).unwrap_err().code,
        "XPST0008"
    );
}

#[test]
fn numbers_sort_numerically_without_a_data_type_and_mixed_types_are_an_error() {
    let sheet = |items: &str| {
        format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:for-each select="{items}"><xsl:sort select="."/><xsl:value-of select="."/>,</xsl:for-each></xsl:template></xsl:stylesheet>"#
        )
    };
    let out = rust_xslt::Stylesheet::compile(&sheet("(10, 9, 100, 2)"))
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert_eq!(out, "2,9,10,100,");
    let error = rust_xslt::Stylesheet::compile(&sheet("(1 to 3, 'fred')"))
        .unwrap()
        .transform("<d/>")
        .unwrap_err();
    assert_eq!(error.code, "XTDE1030");
}

#[test]
fn a_dynamic_sort_language_must_be_valid() {
    let sheet = |lang: &str| {
        format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:param name="l" select="'{lang}'"/><xsl:template match="/"><xsl:for-each select="(2, 1)"><xsl:sort select="." lang="{{$l}}"/><xsl:value-of select="."/></xsl:for-each></xsl:template></xsl:stylesheet>"#
        )
    };
    let ok = rust_xslt::Stylesheet::compile(&sheet("de"))
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert_eq!(ok, "12");
    let error = rust_xslt::Stylesheet::compile(&sheet("not a language"))
        .unwrap()
        .transform("<d/>")
        .unwrap_err();
    assert_eq!(error.code, "XTDE0030");
}
