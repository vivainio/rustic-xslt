use rust_xslt::Stylesheet;

fn run(expr: &str) -> Result<String, rust_xslt::Diagnostic> {
    let expr = expr
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;");
    Stylesheet::compile(&format!(
        r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:map="http://www.w3.org/2005/xpath-functions/map"><xsl:output method="text"/>
        <xsl:template match="/"><xsl:sequence select="{expr}"/></xsl:template></xsl:stylesheet>"#
    ))?
    .transform("<r/>")
}
fn check(cases: &[(&str, &str)]) {
    for (expr, expected) in cases {
        assert_eq!(run(expr).unwrap(), *expected, "{expr}");
    }
}

#[test]
fn the_generator_map_has_a_number_and_two_functions() {
    check(&[
        (
            "sort(map:keys(random-number-generator()))",
            "next number permute",
        ),
        (
            "let $r := random-number-generator()?number return $r ge 0 and $r lt 1",
            "true",
        ),
        (
            "random-number-generator()?next() instance of map(*)",
            "true",
        ),
        ("count(random-number-generator()?permute((1 to 5)))", "5"),
    ]);
}
#[test]
fn the_same_seed_gives_the_same_stream() {
    check(&[
        (
            "random-number-generator('s')?number = random-number-generator('s')?number",
            "true",
        ),
        (
            "random-number-generator('s')?number = random-number-generator('t')?number",
            "false",
        ),
        (
            "random-number-generator(42)?next()?number = random-number-generator(42)?next()?number",
            "true",
        ),
        (
            "random-number-generator('s')?number = random-number-generator('s')?next()?number",
            "false",
        ),
    ]);
}
#[test]
fn permute_returns_the_same_items_in_some_order() {
    check(&[
        (
            "sort(random-number-generator('p')?permute((1 to 10))) = (1 to 10)",
            "true",
        ),
        (
            "deep-equal(random-number-generator('p')?permute((1 to 10)), random-number-generator('p')?permute((1 to 10)))",
            "true",
        ),
        ("empty(random-number-generator()?permute(()))", "true"),
        (
            "string-join(random-number-generator('q')?permute('a'), '')",
            "a",
        ),
    ]);
}
#[test]
fn a_seed_must_be_a_single_value() {
    assert_eq!(
        run("random-number-generator((1, 2))").unwrap_err().code,
        "XPTY0004"
    );
}
