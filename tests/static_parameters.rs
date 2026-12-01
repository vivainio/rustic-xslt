use rust_xslt::{ParameterValue, Stylesheet};
use std::collections::BTreeMap;

const SHEET: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="text"/>
  <xsl:param name="mode" static="yes" select="'default'"/>
  <xsl:template match="/">
    <xsl:text use-when="$mode = 'fast'">fast-</xsl:text>
    <xsl:text use-when="$mode = 'default'">default-</xsl:text>
    <xsl:value-of select="$mode"/>
  </xsl:template>
</xsl:stylesheet>"#;

fn run(params: &[(&str, ParameterValue)]) -> String {
    let map: BTreeMap<_, _> = params
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    Stylesheet::with_static_parameters(&map, || Stylesheet::compile(SHEET))
        .unwrap()
        .unwrap()
        .transform("<r/>")
        .unwrap()
}

#[test]
fn static_parameters_default_to_their_declared_value() {
    assert_eq!(run(&[]), "default-default");
}

#[test]
fn supplied_static_parameters_drive_use_when_and_dynamic_references() {
    assert_eq!(run(&[("mode", "fast".into())]), "fast-fast");
}

#[test]
fn supplied_values_do_not_leak_into_later_compilations() {
    assert_eq!(run(&[("mode", "fast".into())]), "fast-fast");
    assert_eq!(run(&[]), "default-default");
    assert_eq!(
        Stylesheet::compile(SHEET)
            .unwrap()
            .transform("<r/>")
            .unwrap(),
        "default-default"
    );
}

#[test]
fn a_supplied_value_satisfies_a_required_static_parameter() {
    let source = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
      <xsl:output method="text"/>
      <xsl:param name="needed" required="yes" static="yes"/>
      <xsl:template match="/"><xsl:value-of select="$needed"/></xsl:template>
    </xsl:stylesheet>"#;
    let map: BTreeMap<_, _> = [("needed".to_owned(), ParameterValue::from("given"))].into();
    let sheet = Stylesheet::with_static_parameters(&map, || Stylesheet::compile(source))
        .unwrap()
        .unwrap();
    assert_eq!(sheet.transform("<r/>").unwrap(), "given");
}
