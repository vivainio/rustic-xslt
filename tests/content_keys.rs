use rust_xslt::Stylesheet;

fn run(body: &str, top: &str, source: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:output method="text"/>
        {top}<xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    ))?
    .transform(source)
}
const SOURCE: &str = "<r><i k='c'>3</i><i k='a'>1</i><i k='b'>2</i></r>";

#[test]
fn a_sort_key_may_be_a_sequence_constructor() {
    // The key is computed by content, with the item as context.
    let got = run(
        r#"<xsl:for-each select="r/i"><xsl:sort><xsl:value-of select="@k"/></xsl:sort><xsl:value-of select="."/></xsl:for-each>"#,
        "",
        SOURCE,
    );
    assert_eq!(got.unwrap(), "123");
    let descending = run(
        r#"<xsl:for-each select="r/i"><xsl:sort order="descending" data-type="number"><xsl:value-of select="."/></xsl:sort><xsl:value-of select="@k"/></xsl:for-each>"#,
        "",
        SOURCE,
    );
    assert_eq!(descending.unwrap(), "cba");
}
#[test]
fn a_key_use_may_be_a_sequence_constructor() {
    let top = r#"<xsl:key name="k" match="i"><xsl:value-of select="upper-case(@k)"/></xsl:key>"#;
    assert_eq!(
        run(r#"<xsl:value-of select="key('k', 'B')"/>"#, top, SOURCE).unwrap(),
        "2"
    );
}
#[test]
fn a_merge_key_may_be_a_sequence_constructor() {
    let merged = run(
        r#"<xsl:merge>
            <xsl:merge-source select="r/i"><xsl:merge-key><xsl:value-of select="@k"/></xsl:merge-key></xsl:merge-source>
            <xsl:merge-action><xsl:value-of select="current-merge-key()"/></xsl:merge-action>
        </xsl:merge>"#,
        "",
        SOURCE,
    );
    assert_eq!(merged.unwrap(), "abc");
}
#[test]
fn an_accumulator_rule_may_be_a_sequence_constructor_using_value() {
    let top = r#"<xsl:mode use-accumulators="n"/><xsl:accumulator name="n" as="xs:integer" initial-value="0">
        <xsl:accumulator-rule match="i"><xsl:sequence select="$value + xs:integer(.)"/></xsl:accumulator-rule>
    </xsl:accumulator>"#;
    assert_eq!(
        run(
            r#"<xsl:value-of select="r/i[last()]/accumulator-after('n')"/>"#,
            top,
            SOURCE
        )
        .unwrap(),
        "6"
    );
}

#[test]
fn perform_sort_may_have_arbitrary_content() {
    let got = run(
        r#"<xsl:variable name="s"><xsl:perform-sort><xsl:sort select="."/><xsl:for-each select="r/i"><xsl:sequence select="string(@k)"/></xsl:for-each></xsl:perform-sort></xsl:variable><xsl:value-of select="$s"/>"#,
        "",
        SOURCE,
    );
    assert_eq!(got.unwrap(), "a b c");
}

#[test]
fn an_empty_text_node_separates_adjacent_atomic_values() {
    // Without the empty text node the values are separated by a space; with it they are not.
    let spaced = run(r#"<xsl:sequence select="(1, 2)"/>"#, "", SOURCE).unwrap();
    assert_eq!(spaced, "1 2");
    let split = run(
        r#"<xsl:for-each select="1 to 2"><xsl:sequence select="."/><xsl:text/></xsl:for-each>"#,
        "",
        SOURCE,
    )
    .unwrap();
    assert_eq!(split, "12");
}
