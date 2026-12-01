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

#[test]
fn an_import_after_an_include_sees_the_included_static_variables() {
    // DocBook places xsl:import after xsl:include; the imported module's use-when must see the
    // static variable declared by the included one.
    let main = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
        <xsl:include href="vars.xsl"/>
        <xsl:import href="late.xsl"/>
        <xsl:output method="text"/>
        <xsl:template match="/"><xsl:call-template name="late"/></xsl:template>
    </xsl:stylesheet>"#;
    let resolver = |uri: &str| -> Result<String, rust_xslt::Diagnostic> {
        let text = match uri {
            "vars.xsl" => {
                r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:variable name="mode" static="yes" as="xs:string*" select="('a','b')"/></xsl:stylesheet>"#
            }
            "late.xsl" => {
                r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template name="late"><xsl:text use-when="'b' = $mode">seen</xsl:text></xsl:template></xsl:stylesheet>"#
            }
            _ => {
                return Err(rust_xslt::Diagnostic {
                    code: "FODC0002".into(),
                    message: format!("missing {uri}"),
                    phase: "compile",
                    line: 0,
                    column: 0,
                });
            }
        };
        Ok(text.to_owned())
    };
    let sheet = Stylesheet::compile_with_resolver(main, &resolver).unwrap();
    assert_eq!(sheet.transform("<r/>").unwrap(), "seen");
}
