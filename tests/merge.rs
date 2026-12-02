use rust_xslt::Stylesheet;

fn run(body: &str) -> Result<String, rust_xslt::Diagnostic> {
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>
        <xsl:template match="/">{body}</xsl:template></xsl:stylesheet>"#
    ))?
    .transform("<r><a><i k='1'>a1</i><i k='3'>a3</i><i k='5'>a5</i></a><b><i k='2'>b2</i><i k='3'>b3</i><i k='4'>b4</i></b></r>")
}

#[test]
fn merge_interleaves_sorted_sources_and_groups_equal_keys() {
    assert_eq!(
        run(r#"<xsl:merge>
            <xsl:merge-source name="a" select="/r/a/i"><xsl:merge-key select="xs:integer(@k)" xmlns:xs="http://www.w3.org/2001/XMLSchema" data-type="number"/></xsl:merge-source>
            <xsl:merge-source name="b" select="/r/b/i"><xsl:merge-key select="@k" data-type="number"/></xsl:merge-source>
            <xsl:merge-action><xsl:value-of select="current-merge-key(), string-join(current-merge-group(), '+')" separator="="/><xsl:text> </xsl:text></xsl:merge-action>
        </xsl:merge>"#).unwrap(),
        "1=a1 2=b2 3=a3+b3 4=b4 5=a5 "
    );
}
#[test]
fn current_merge_group_can_select_one_source() {
    assert_eq!(
        run(r#"<xsl:merge>
            <xsl:merge-source name="a" select="/r/a/i"><xsl:merge-key select="@k" data-type="number"/></xsl:merge-source>
            <xsl:merge-source name="b" select="/r/b/i"><xsl:merge-key select="@k" data-type="number"/></xsl:merge-source>
            <xsl:merge-action><xsl:value-of select="count(current-merge-group('a')), count(current-merge-group('b'))" separator=""/>;</xsl:merge-action>
        </xsl:merge>"#).unwrap(),
        "10;01;11;01;10;"
    );
}
#[test]
fn descending_keys_and_for_each_item_are_supported() {
    assert_eq!(
        run(r#"<xsl:merge>
            <xsl:merge-source for-each-item="/r/a, /r/b" select="i"><xsl:merge-key select="@k" data-type="number" order="descending"/></xsl:merge-source>
            <xsl:merge-action><xsl:value-of select="current-merge-key()"/></xsl:merge-action>
        </xsl:merge>"#).unwrap(),
        "54321"
    );
}
#[test]
fn merge_is_validated_statically() {
    assert_eq!(
        run(r#"<xsl:merge><xsl:merge-action>x</xsl:merge-action></xsl:merge>"#)
            .unwrap_err()
            .code,
        "XTSE0010"
    );
    assert_eq!(
        run(r#"<xsl:merge><xsl:merge-source select="/r"/><xsl:merge-action>x</xsl:merge-action></xsl:merge>"#)
            .unwrap_err()
            .code,
        "XTSE0010"
    );
    assert_eq!(
        run(r#"<xsl:value-of select="current-merge-group()"/>"#)
            .unwrap_err()
            .code,
        "XTDE3480"
    );
}

#[test]
fn current_merge_group_with_an_unknown_source_name_is_an_error() {
    let run = |name: &str| {
        rust_xslt::Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><xsl:merge>
                <xsl:merge-source name="one" select="r/i"><xsl:merge-key select="string(.)"/></xsl:merge-source>
                <xsl:merge-source name="two" select="r/j"><xsl:merge-key select="string(.)"/></xsl:merge-source>
                <xsl:merge-action><xsl:value-of select="count(current-merge-group('{name}'))"/></xsl:merge-action>
            </xsl:merge></xsl:template></xsl:stylesheet>"#
        ))
        .unwrap()
        .transform("<r><i>a</i><j>b</j></r>")
    };
    // A known source with no members in a group is fine; an unknown one is XTDE3490.
    assert_eq!(run("one").unwrap(), "10");
    assert_eq!(run("three").unwrap_err().code, "XTDE3490");
}
