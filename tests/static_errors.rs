use rust_xslt::Stylesheet;

fn code(sheet_body: &str) -> String {
    match Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{sheet_body}</xsl:stylesheet>"#
    )) {
        Ok(_) => panic!("expected a static error"),
        Err(error) => error.code,
    }
}
fn code_with_head(head: &str, body: &str) -> String {
    match Stylesheet::compile(&format!(
        r#"<xsl:stylesheet {head} xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:stylesheet>"#
    )) {
        Ok(_) => panic!("expected a static error"),
        Err(error) => error.code,
    }
}

#[test]
fn the_version_attribute_has_distinct_error_codes() {
    assert_eq!(code_with_head("", "<xsl:template match='/'/>"), "XTSE0010");
    assert_eq!(code_with_head(r#"version="2.0e3""#, ""), "XTSE0110");
    assert_eq!(code_with_head(r#"version="'2.0'""#, ""), "XTSE0110");
    // A version below 1.0 is simply an earlier version, not an error.
    assert!(
        Stylesheet::compile(
            r#"<xsl:stylesheet version="0.5" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"/>"#
        )
        .is_ok()
    );
}
#[test]
fn unknown_attributes_and_misplaced_content_use_the_specific_codes() {
    // An attribute the element does not allow.
    assert_eq!(
        code(r#"<xsl:template match="/"><xsl:apply-templates name="x"/></xsl:template>"#),
        "XTSE0090"
    );
    // A missing required attribute wins over an unknown one.
    assert_eq!(code(r#"<xsl:include iref="x.xsl"/>"#), "XTSE0010");
    // Content in an element that must be empty.
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:apply-templates>text</xsl:apply-templates></xsl:template>"#
        ),
        "XTSE0010"
    );
    assert_eq!(
        code(r#"<xsl:variable name="v" select="1">text</xsl:variable>"#),
        "XTSE0620"
    );
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:iterate select="1"><xsl:break select="1"><xsl:sequence select="2"/></xsl:break></xsl:iterate></xsl:template>"#
        ),
        "XTSE3125"
    );
    // A sort key after with-param content is fine, but not after a body instruction.
    assert_eq!(
        code(
            r#"<xsl:template match="/"><xsl:for-each select="1">x<xsl:sort select="."/></xsl:for-each></xsl:template>"#
        ),
        "XTSE0010"
    );
}

#[test]
fn any_decimal_version_selects_a_behavior() {
    // '7' + 1 converts the string only in XSLT 1.0 mode; otherwise it is a type error.
    let run = |version: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="{version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:value-of select="'7' + 1"/></xsl:template></xsl:stylesheet>"#
        ))
        .and_then(|sheet| sheet.transform("<r/>"))
        .map_err(|error| error.code)
    };
    assert_eq!(run("1.0"), Ok("8".into()));
    // Below 2.0 is XSLT 1.0 behavior, whatever the minor number.
    assert_eq!(run("1.1"), Ok("8".into()));
    // 2.x, 3.0, a bare 3, and higher (forwards-compatible) versions run with XPath 2.0+ typing.
    for version in ["2.0", "2.5", "3", "3.0", "3.3", "8.5", "25.0"] {
        assert_eq!(run(version), Err("XPTY0004".into()), "{version}");
    }
}
#[test]
fn any_xslt_element_may_carry_a_version() {
    let sheet = Stylesheet::compile(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
        <xsl:template match="/"><xsl:if test="true()" version="3.0">yes</xsl:if></xsl:template></xsl:stylesheet>"#,
    )
    .unwrap();
    assert_eq!(sheet.transform("<r/>").unwrap(), "yes");
}

fn compile_error(body: &str) -> String {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:stylesheet>"#
    ))
    .err()
    .map(|e| e.code)
    .unwrap_or_default()
}
#[test]
fn iteration_control_must_be_lexically_inside_iterate() {
    let call = r#"<xsl:template match="/"><xsl:iterate select="1"><xsl:call-template name="c"/></xsl:iterate></xsl:template>"#;
    assert_eq!(
        compile_error(&format!(
            "{call}<xsl:template name=\"c\"><xsl:break/></xsl:template>"
        )),
        "XTSE0010"
    );
    assert_eq!(
        compile_error(&format!(
            "{call}<xsl:template name=\"c\"><xsl:next-iteration/></xsl:template>"
        )),
        "XTSE0010"
    );
    assert_eq!(
        compile_error(
            r#"<xsl:template match="/"><xsl:iterate select="1"><xsl:if test="true()"><xsl:break/></xsl:if></xsl:iterate></xsl:template>"#
        ),
        ""
    );
}
#[test]
fn analyze_string_fallback_must_come_last() {
    let sheet = |inner: &str| {
        compile_error(&format!(
            r#"<xsl:template match="/"><xsl:analyze-string select="'a'" regex="a">{inner}</xsl:analyze-string></xsl:template>"#
        ))
    };
    assert_eq!(
        sheet("<xsl:matching-substring/><xsl:fallback/><xsl:non-matching-substring/>"),
        "XTSE0010"
    );
    assert_eq!(
        sheet("<xsl:matching-substring/><xsl:non-matching-substring/><xsl:fallback/>"),
        ""
    );
}
#[test]
fn static_declarations_must_not_have_content() {
    assert_eq!(
        compile_error(r#"<xsl:param name="p" static="yes">text</xsl:param>"#),
        "XTSE0010"
    );
    assert_eq!(
        compile_error(r#"<xsl:variable name="v" static="yes" select="1"/>"#),
        ""
    );
}

#[test]
fn decimal_format_conflicts_matter_only_at_the_highest_precedence() {
    let format = |extra: &str| {
        format!(
            r#"<xsl:decimal-format name="q" decimal-separator="," grouping-separator="."/>{extra}"#
        )
    };
    assert_eq!(
        compile_error(&format(
            r#"<xsl:decimal-format name="q" decimal-separator="."/>"#
        )),
        "XTSE1290"
    );
    // Identical declarations at one precedence are fine.
    assert_eq!(compile_error(&format(&format("").to_string())), "");
}

#[test]
fn import_need_not_come_first_from_xslt_3() {
    let sheet = |version: &str| {
        Stylesheet::compile_with_resolver(
            &format!(
                r#"<xsl:stylesheet version="{version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:variable name="v" select="1"/><xsl:import href="m.xsl"/></xsl:stylesheet>"#
            ),
            &|_: &str| Ok(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"/>"#.to_owned()),
        )
        .err()
        .map(|e| e.code)
        .unwrap_or_default()
    };
    assert_eq!(sheet("2.0"), "XTSE0200");
    assert_eq!(sheet("3.0"), "");
}

#[test]
fn validation_attributes_without_a_schema() {
    let body = |attr: &str| {
        format!(r#"<xsl:template match="/"><xsl:copy-of select="." {attr}/></xsl:template>"#)
    };
    for fine in ["strip", "preserve", "lax"] {
        assert_eq!(
            compile_error(&body(&format!(r#"validation="{fine}""#))),
            "",
            "{fine}"
        );
    }
    assert_eq!(compile_error(&body(r#"validation="strict""#)), "XTSE1660");
    assert_eq!(compile_error(&body(r#"type="xs:integer""#)), "XTSE1660");
    assert_eq!(compile_error(&body(r#"validation="bogus""#)), "XTSE0020");
}

#[test]
fn forwards_compatible_mode_ignores_later_features() {
    let run = |version: &str, body: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="{version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:new-declaration/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
        ))
        .and_then(|s| s.transform("<r/>"))
    };
    // Unknown declarations and attributes are ignored; unknown instructions use xsl:fallback.
    let got = run(
        "4.0",
        r#"<xsl:future banana="1"><xsl:fallback>ok</xsl:fallback></xsl:future>"#,
    );
    assert_eq!(got.unwrap(), "ok");
    // Without a fallback the instruction fails when it is evaluated.
    let got = run("4.0", r#"<xsl:future/>"#);
    assert_eq!(got.unwrap_err().code, "XTDE1450");
    // At version 3.0 the same stylesheet is not forwards-compatible.
    assert!(run("3.0", r#"<xsl:value-of select="1"/>"#).is_err());
}

#[test]
fn break_and_next_iteration_must_be_last_and_templates_need_match_for_mode() {
    let iterate = |inner: &str| {
        compile_error(&format!(
            r#"<xsl:template match="/"><xsl:iterate select="1">{inner}</xsl:iterate></xsl:template>"#
        ))
    };
    assert_eq!(iterate(r#"<xsl:break/><a/>"#), "XTSE3120");
    assert_eq!(iterate(r#"<xsl:next-iteration/><a/>"#), "XTSE3120");
    assert_eq!(iterate(r#"<a/><xsl:break/>"#), "");
    assert_eq!(
        compile_error(r#"<xsl:template name="t" mode="m"/>"#),
        "XTSE0500"
    );
    assert_eq!(
        compile_error(r#"<xsl:template name="t" priority="2"/>"#),
        "XTSE0500"
    );
    assert_eq!(compile_error(r#"<xsl:template mode="m"/>"#), "XTSE0500");
}

#[test]
fn attribute_values_are_validated_statically() {
    let merge = |attrs: &str| {
        compile_error(&format!(
            r#"<xsl:template match="/"><xsl:merge><xsl:merge-source select="1" {attrs}><xsl:merge-key select="."/></xsl:merge-source><xsl:merge-action/></xsl:merge></xsl:template>"#
        ))
    };
    assert_eq!(merge(r#"name="a.b""#), "");
    assert_eq!(merge(r#"name="....""#), "XTSE0020");
    assert_eq!(merge(r#"streamable="no""#), "");
    assert_eq!(merge(r#"streamable="No""#), "XTSE0020");
    assert_eq!(
        compile_error(r#"<xsl:variable name="v" static="" select="1"/>"#),
        "XTSE0020"
    );
    assert_eq!(
        compile_error(r#"<xsl:variable name="v" static="yes" select="1"/>"#),
        ""
    );
    let sort = |lang: &str| {
        compile_error(&format!(
            r#"<xsl:template match="/"><xsl:for-each select="1"><xsl:sort lang="{lang}"/></xsl:for-each></xsl:template>"#
        ))
    };
    assert_eq!(sort("de"), "");
    assert_eq!(sort("{'de'}"), "");
    assert_eq!(sort("'de'"), "XTSE0020");
}

#[test]
fn terminating_messages_use_their_error_code() {
    let run = |attr: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:e="urn:e"><xsl:template match="/"><xsl:message terminate="yes" {attr}>stop</xsl:message></xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
        .transform("<r/>")
        .unwrap_err()
        .code
    };
    assert_eq!(run(""), "XTMM9000");
    assert_eq!(run(r#"error-code="e:boom""#), "Q{urn:e}boom");
    assert_eq!(run(r#"error-code="plain""#), "Q{}plain");
    assert_eq!(run(r#"error-code="Q{{urn:x}}y""#), "Q{urn:x}y");
    // A value that is not a QName reverts to the default code.
    assert_eq!(run(r#"error-code="1bad""#), "XTMM9000");
}

#[test]
fn old_versions_run_in_backwards_compatible_mode_and_unknown_elements_are_errors() {
    let run = |version: &str, body: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="{version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
        ))
        .and_then(|s| s.transform("<r/>"))
    };
    assert_eq!(
        run("0.5", r#"<xsl:value-of select="1 to 3"/>"#).unwrap(),
        "1"
    );
    assert_eq!(
        run("-29", r#"<xsl:value-of select="1 to 3"/>"#).unwrap(),
        "1"
    );
    // A name XSLT does not define is an invalid element, not an unsupported feature.
    assert_eq!(
        run("3.0", "<xsl:exciting-new-feature/>").unwrap_err().code,
        "XTSE0010"
    );
    assert_eq!(
        run("0.5", "<xsl:exciting-new-feature/>").unwrap_err().code,
        "XTSE0010"
    );
}

#[test]
fn priority_and_namespace_instruction_values_are_validated() {
    assert_eq!(
        compile_error(r#"<xsl:template match="a" priority="2.0e2"/>"#),
        "XTSE0530"
    );
    assert_eq!(
        compile_error(r#"<xsl:template match="a" priority="INF"/>"#),
        "XTSE0530"
    );
    assert_eq!(
        compile_error(r#"<xsl:template match="a" priority="-1.5"/>"#),
        ""
    );
    let namespace = |name: &str, value: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><out><xsl:namespace name="{name}">{value}</xsl:namespace></out></xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
        .transform("<r/>")
        .err()
        .map(|e| e.code)
        .unwrap_or_default()
    };
    assert_eq!(namespace("p", "urn:p"), "");
    assert_eq!(namespace("p", ""), "XTDE0930");
    assert_eq!(namespace("p", "http://www.w3.org/2000/xmlns/"), "XTDE0905");
    assert_eq!(namespace("xmlns", "urn:p"), "XTDE0920");
    assert_eq!(namespace("xml", "urn:p"), "XTDE0925");
    assert_eq!(
        namespace("p", "http://www.w3.org/XML/1998/namespace"),
        "XTDE0925"
    );
    assert_eq!(namespace("xml", "http://www.w3.org/XML/1998/namespace"), "");
}

#[test]
fn a_literal_is_not_a_pattern_step() {
    assert_eq!(
        compile_error(r#"<xsl:template match="name/1223"/>"#),
        "XTSE0340"
    );
    assert_eq!(
        compile_error(r#"<xsl:template match="name/'x'"/>"#),
        "XTSE0340"
    );
    assert_eq!(compile_error(r#"<xsl:template match="name/child"/>"#), "");
}

#[test]
fn misplaced_xslt_elements_and_top_level_content_have_specific_codes() {
    let wrap = |body: &str| {
        format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:stylesheet>"#
        )
    };
    for (body, code) in [
        (
            r#"<xsl:template match="/"><xsl:key name="k" match="*" use="1"/></xsl:template>"#,
            "XTSE0010",
        ),
        (
            r#"<xsl:template match="/"><xsl:sort select="1"/></xsl:template>"#,
            "XTSE0010",
        ),
        (r#"<xsl:apply-templates/>"#, "XTSE0010"),
        (r#"text"#, "XTSE0120"),
        (r#"<element/>"#, "XTSE0130"),
    ] {
        assert_eq!(
            Stylesheet::compile(&wrap(body)).unwrap_err().code,
            code,
            "{body}"
        );
    }
}

#[test]
fn an_executed_package_cannot_reference_abstract_templates() {
    let package = r#"<xsl:package name="urn:p" package-version="1.0" version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template name="main"><xsl:call-template name="t"/></xsl:template><xsl:template name="t" visibility="abstract"/></xsl:package>"#;
    assert_eq!(Stylesheet::compile(package).unwrap_err().code, "XTSE3080");
}

#[test]
fn use_when_on_xslt_elements_must_be_unprefixed() {
    let sheet = |attribute: &str| {
        format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><r><xsl:value-of select="1" {attribute}/></r></xsl:template></xsl:stylesheet>"#
        )
    };
    for attribute in [r#"xsl:use-when="false()""#, r#"xsl:use-when="true()""#] {
        assert_eq!(
            Stylesheet::compile(&sheet(attribute)).unwrap_err().code,
            "XTSE0090"
        );
    }
    // The unprefixed attribute excludes the element before its other attributes are checked.
    let excluded = sheet(r#"xsl:use-when="true()" use-when="false()""#);
    assert!(Stylesheet::compile(&excluded).is_ok());
}

#[test]
fn static_variables_can_hold_parsed_xml_and_json_trees() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
        <xsl:variable name="x" static="yes" select="parse-xml('&lt;d>&lt;e/>&lt;e/>&lt;/d>')"/>
        <xsl:variable name="j" static="yes" select="json-to-xml('[1,2,3]')"/>
        <xsl:template match="/"><xsl:value-of select="count($x//e), count($j//*[local-name() = 'number'])" separator=" "/></xsl:template></xsl:stylesheet>"#;
    let out = Stylesheet::compile(sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap();
    assert_eq!(out, "2 3");
}

#[test]
fn apply_templates_without_select_needs_a_node_context_item() {
    let sheet = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><xsl:for-each select="1 to 2"><xsl:apply-templates/></xsl:for-each></xsl:template></xsl:stylesheet>"#;
    let error = Stylesheet::compile(sheet)
        .unwrap()
        .transform("<d/>")
        .unwrap_err();
    assert_eq!(error.code, "XTTE0510");
}

#[test]
fn schema_attributes_on_literal_result_elements_are_static_errors() {
    let lre = |attrs: &str| {
        code(&format!(
            "<xsl:template match='/'><out {attrs}/></xsl:template>"
        ))
    };
    assert_eq!(lre(r#"xsl:banana="3""#), "XTSE0805");
    assert_eq!(lre(r#"xsl:type="xs:untyped""#), "XTSE1660");
    assert_eq!(lre(r#"xsl:validation="strict""#), "XTSE1660");
    assert_eq!(
        code_with_head(r#"version="3.0" default-validation="strict""#, ""),
        "XTSE1660"
    );
    assert!(
        Stylesheet::compile(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/"><out xsl:validation="strip"/></xsl:template></xsl:stylesheet>"#
        )
        .is_ok()
    );
}

#[test]
fn a_value_that_is_not_a_pattern_is_xtse0340() {
    assert_eq!(
        code("<xsl:template match='/'><xsl:number count='2+2'/></xsl:template>"),
        "XTSE0340"
    );
    assert_eq!(
        code("<xsl:template match='processing-instruction(a:b)'/>"),
        "XTSE0340"
    );
}

#[test]
fn key_names_attribute_sets_and_aliases_use_their_specific_codes() {
    assert_eq!(
        code("<xsl:template match='/'><xsl:value-of select=\"key('bad:k', 1)\"/></xsl:template>"),
        "XTDE1260"
    );
    assert_eq!(
        code(
            "<xsl:template match='/'><xsl:element name='e' use-attribute-sets='#z'/></xsl:template>"
        ),
        "XTSE0710"
    );
    assert_eq!(
        code_with_head(
            r#"version="3.0" xmlns:a="urn:x" xmlns:b="urn:x" xmlns:c="urn:c""#,
            r#"<xsl:namespace-alias stylesheet-prefix="a" result-prefix="c"/><xsl:namespace-alias stylesheet-prefix="b" result-prefix="xml"/>"#
        ),
        "XTSE0810"
    );
}

#[test]
fn standalone_and_doctype_need_a_single_root_element() {
    let run = |output: &str, body: &str| {
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output {output}/><xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
        .transform("<r/>")
        .err()
        .map(|e| e.code)
        .unwrap_or_default()
    };
    assert_eq!(run(r#"standalone="yes""#, "<a/><a/>"), "SEPM0004");
    assert_eq!(run(r#"doctype-system="x.dtd""#, "<a/><a/>"), "SEPM0004");
    assert_eq!(run(r#"standalone="yes""#, "<a/>"), "");
    assert_eq!(run("", "<a/><a/>"), "");
}

#[test]
fn an_ignored_fallback_still_checks_its_use_when_conditions() {
    let fallback = |inner: &str| {
        code(&format!(
            "<xsl:template match='/'><xsl:value-of><xsl:text>x</xsl:text><xsl:fallback>{inner}</xsl:fallback></xsl:value-of></xsl:template>"
        ))
    };
    assert_eq!(
        fallback("<row xsl:use-when='invalid///xpath'/>"),
        "XPST0003"
    );
    assert_eq!(
        fallback("<xsl:text xsl:use-when='true()'>x</xsl:text>"),
        "XTSE0090"
    );
}
