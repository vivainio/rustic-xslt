use rust_xslt::Stylesheet;
fn run(body: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#))?
        .transform("<r>v</r>")
}
#[test]
fn messages_do_not_contribute_to_the_result() {
    assert_eq!(run("a<xsl:message>hello</xsl:message>b").unwrap(), "ab");
    assert_eq!(run("<xsl:message select='r'/>x").unwrap(), "x");
    assert_eq!(
        run("<xsl:message terminate='no'>t</xsl:message>y").unwrap(),
        "y"
    );
}
#[test]
fn terminating_messages_stop_the_transformation_with_their_text() {
    let error = run("a<xsl:message terminate='yes'>stop <xsl:value-of select='r'/></xsl:message>b")
        .unwrap_err();
    assert_eq!(error.code, "XTMM9000");
    assert!(error.message.contains("stop v"), "{}", error.message);
    assert!(run("<xsl:message terminate='maybe'/>").is_err());
}
#[test]
fn messages_are_collected_in_order_for_callers_that_ask() {
    let sheet = Stylesheet::compile(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:message>first</xsl:message>x<xsl:message select="1 + 1"/><xsl:message terminate="no">third <xsl:value-of select="'!'"/></xsl:message></xsl:template></xsl:stylesheet>"#).unwrap();
    let result = sheet
        .transform_with_documents("<r/>", &rust_xslt::TransformOptions::default())
        .unwrap();
    assert_eq!(result.principal, "x");
    assert_eq!(result.messages, vec!["first", "2", "third !"]);
}
#[test]
fn assertions_fail_with_their_message_and_pass_silently() {
    assert_eq!(
        run("a<xsl:assert test='1 = 1'>never</xsl:assert>b").unwrap(),
        "ab"
    );
    let failure =
        run("<xsl:assert test='1 = 2'>value was <xsl:value-of select='1 + 1'/></xsl:assert>")
            .unwrap_err();
    assert_eq!(failure.code, "XTMM9001");
    assert!(
        failure.message.contains("value was 2"),
        "{}",
        failure.message
    );
    assert_eq!(
        run("<xsl:assert test=\"false()\" select=\"'plain'\"/>")
            .unwrap_err()
            .code,
        "XTMM9001"
    );
    assert!(run("<xsl:assert/>").is_err());
}

#[test]
fn messages_and_assertions_work_during_raw_sequence_collection() {
    let sheet = Stylesheet::compile(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:where-populated><xsl:message>from <xsl:value-of select="r"/></xsl:message><xsl:sequence select="'kept'"/></xsl:where-populated><xsl:sequence><xsl:message select="'next'"/><xsl:on-empty select="'fallback'"/></xsl:sequence></xsl:template></xsl:stylesheet>"#).unwrap();
    let result = sheet
        .transform_with_documents("<r>v</r>", &Default::default())
        .unwrap();
    assert_eq!(result.principal, "kept fallback");
    assert_eq!(result.messages, ["from v", "next"]);
    let failure = run(r#"<xsl:where-populated><xsl:assert test="false()">failure <xsl:value-of select="r"/></xsl:assert><xsl:sequence select="'ignored'"/></xsl:where-populated>"#).unwrap_err();
    assert_eq!(failure.code, "XTMM9001");
    assert_eq!(failure.message, "failure v");
    let failure = run(r#"<xsl:where-populated><xsl:message terminate="yes">stop <xsl:value-of select="r"/></xsl:message></xsl:where-populated>"#).unwrap_err();
    assert_eq!(failure.code, "XTMM9000");
    assert_eq!(failure.message, "stop v");
}

#[test]
fn terminate_may_be_a_value_template_and_select_may_combine_with_content() {
    let sheet = |attrs: &str, body: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:param name="t" select="'no'"/><xsl:template match="/">a<xsl:message {attrs}>{body}</xsl:message>b</xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
    };
    let result = sheet(r#"terminate="{$t}" select="'one'""#, "two")
        .transform_with_documents("<r/>", &rust_xslt::TransformOptions::default())
        .unwrap();
    assert_eq!(result.principal, "ab");
    assert_eq!(result.messages, vec!["onetwo".to_string()]);
    let stop = sheet(r#"terminate="{'maybe'}""#, "x").transform("<r/>");
    assert_eq!(stop.unwrap_err().code, "XTDE0030");
    let stop = sheet(r#"terminate="{'yes'}""#, "x").transform("<r/>");
    assert_eq!(stop.unwrap_err().code, "XTMM9000");
}
