use rust_xslt::Stylesheet;
fn run(body: &str, source: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#))?
        .transform(source)
}
#[test]
fn matching_and_non_matching_substrings_are_visited_in_order() {
    let body = r#"<xsl:analyze-string select="r" regex="[0-9]+"><xsl:matching-substring>[<xsl:value-of select="."/>]</xsl:matching-substring><xsl:non-matching-substring>(<xsl:value-of select="."/>)</xsl:non-matching-substring></xsl:analyze-string>"#;
    assert_eq!(run(body, "<r>ab12cd345</r>").unwrap(), "(ab)[12](cd)[345]");
    assert_eq!(run(body, "<r>7</r>").unwrap(), "[7]");
    assert_eq!(run(body, "<r>xyz</r>").unwrap(), "(xyz)");
    assert_eq!(run(body, "<r/>").unwrap(), "");
}
#[test]
fn regex_groups_and_flags_are_available_to_the_matching_body() {
    let body = r#"<xsl:analyze-string select="'k1=v1;K2=v2'" regex="(\w+)=(\w+)" flags="i"><xsl:matching-substring><xsl:value-of select="regex-group(2), regex-group(1)"/>|</xsl:matching-substring></xsl:analyze-string>"#;
    assert_eq!(run(body, "<r/>").unwrap(), "v1 k1|v2 K2|");
    let optional = r#"<xsl:analyze-string select="'ab'" regex="a(x)?b"><xsl:matching-substring>[<xsl:value-of select="regex-group(1)"/>]<xsl:value-of select="regex-group(9)"/></xsl:matching-substring></xsl:analyze-string>"#;
    assert_eq!(run(optional, "<r/>").unwrap(), "[]");
    let avt = r#"<xsl:analyze-string select="'a-b'" regex="{'-'}"><xsl:non-matching-substring><xsl:value-of select="."/>,</xsl:non-matching-substring></xsl:analyze-string>"#;
    assert_eq!(run(avt, "<r/>").unwrap(), "a,b,");
}
#[test]
fn analyze_string_errors() {
    // XSLT 3.0 allows a pattern that matches the empty string; the segments are numbered.
    assert_eq!(
        run(r#"<xsl:analyze-string select="'ab'" regex="x*"><xsl:matching-substring>[<xsl:value-of select="position(), last()" separator="/"/>]</xsl:matching-substring><xsl:non-matching-substring>(<xsl:value-of select="."/>)</xsl:non-matching-substring></xsl:analyze-string>"#, "<r/>").unwrap(),
        "[1/5](a)[3/5](b)[5/5]"
    );
    assert_eq!(
        run(r#"<xsl:analyze-string select="'a'" regex="a"/>"#, "<r/>")
            .unwrap_err()
            .code,
        "XTSE1130"
    );
    assert!(run(r#"<xsl:analyze-string select="'a'" regex="("><xsl:matching-substring/></xsl:analyze-string>"#, "<r/>").is_err());
    assert!(run(r#"<xsl:analyze-string select="(1,2)" regex="a"><xsl:matching-substring/></xsl:analyze-string>"#, "<r/>").is_err());
}

#[test]
fn the_instruction_reports_bad_patterns_and_flags_with_its_own_codes() {
    let run = |attributes: &str| {
        let sheet = format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><xsl:analyze-string select="'abc'" {attributes}><xsl:matching-substring>x</xsl:matching-substring></xsl:analyze-string></xsl:template></xsl:stylesheet>"#
        );
        rust_xslt::Stylesheet::compile(&sheet)
            .unwrap()
            .transform("<d/>")
            .unwrap_err()
            .code
    };
    assert_eq!(run(r#"regex="(""#), "XTDE1140");
    assert_eq!(run(r#"regex="a" flags="z""#), "XTDE1145");
}

#[test]
fn templates_applied_from_a_matching_body_see_the_captured_groups() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:variable name="root" select="/"/>
        <xsl:template match="/"><xsl:analyze-string select="'a1b2'" regex="([a-z])([0-9])"><xsl:matching-substring><xsl:apply-templates select="$root" mode="m"/>;</xsl:matching-substring></xsl:analyze-string>|<xsl:value-of select="regex-group(1)"/></xsl:template>
        <xsl:template match="/" mode="m"><xsl:value-of select="regex-group(2), regex-group(1)" separator=""/></xsl:template></xsl:stylesheet>"#;
    let out = Stylesheet::compile(sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert_eq!(out, "1a;2b;|");
}

#[test]
fn the_input_must_be_a_single_string() {
    let code = |select: &str| {
        run(
            &format!(r#"<xsl:analyze-string select="{select}" regex="a"><xsl:matching-substring/></xsl:analyze-string>"#),
            "<r/>",
        )
        .unwrap_err()
        .code
    };
    assert_eq!(code("1"), "XPTY0004");
    assert_eq!(code("('a', 'b')"), "XPTY0004");
}

#[test]
fn the_function_returns_an_analyze_string_result_tree() {
    let body = r#"<xsl:copy-of select="analyze-string('ab12c', '(\d)(\d)?')"/>"#;
    let out = Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#))
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert!(
        out.contains(r#"<non-match>ab</non-match><match><group nr="1">1</group><group nr="2">2</group></match><non-match>c</non-match>"#),
        "{out}"
    );
    let nested = run(
        r#"<xsl:value-of select="analyze-string('xay', '(a)')/*/*[2]/*/@nr"/>"#,
        "<d/>",
    )
    .unwrap();
    assert_eq!(nested, "1");
}
