use rust_xslt::{ParameterValue, Stylesheet};
use std::collections::BTreeMap;

fn compile(source: &str, statics: &[(&str, ParameterValue)]) -> Stylesheet {
    let map: BTreeMap<_, _> = statics
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    Stylesheet::with_static_parameters(&map, || Stylesheet::compile(source))
        .unwrap()
        .unwrap()
}

const SHEET: &str = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:output method="text"/>
  <xsl:param name="path" static="yes" select="'/r/a'"/>
  <xsl:param name="sep" static="yes" select="'-'"/>
  <xsl:template match="/"><xsl:value-of _select="{$path}/@v" _separator="{$sep}{$sep}"/></xsl:template>
</xsl:stylesheet>"#;

#[test]
fn shadow_attributes_take_their_value_from_static_parameters() {
    let sheet = compile(SHEET, &[]);
    assert_eq!(
        sheet.transform("<r><a v='1'/><a v='2'/></r>").unwrap(),
        "1--2"
    );
}
#[test]
fn supplied_static_parameters_change_shadow_attributes() {
    let sheet = compile(SHEET, &[("path", "/r/b".into()), ("sep", "+".into())]);
    assert_eq!(
        sheet
            .transform("<r><a v='1'/><b v='7'/><b v='8'/></r>")
            .unwrap(),
        "7++8"
    );
}
#[test]
fn shadow_attributes_may_only_use_static_variables() {
    // A non-static parameter is not visible to a shadow attribute.
    let source = SHEET.replace("{$path}/@v", "{$dynamic}/@v").replace(
        "<xsl:template",
        "<xsl:param name=\"dynamic\" select=\"'/r/a'\"/><xsl:template",
    );
    let error = Stylesheet::compile(&source).err().unwrap();
    assert!(error.code.starts_with("XPST") || error.code.starts_with("XTSE"));
}

#[test]
fn a_shadow_attribute_on_the_root_replaces_the_plain_attribute() {
    // Both attributes name the package version; the shadow one wins, so there is no duplicate.
    let source = r#"<xsl:package xmlns:xsl="http://www.w3.org/1999/XSL/Transform" name="urn:x"
        package-version="3.0" _package-version="4.0" version="3.0">
      <xsl:output method="text"/>
      <xsl:template name="xsl:initial-template" visibility="public">ok</xsl:template>
    </xsl:package>"#;
    let options = rust_xslt::TransformOptions {
        initial_template: Some("Q{http://www.w3.org/1999/XSL/Transform}initial-template".into()),
        ..Default::default()
    };
    assert_eq!(
        Stylesheet::compile(source)
            .unwrap()
            .transform_with_options("<r/>", &options)
            .unwrap(),
        "ok"
    );
    // The shadow value is validated like the plain one.
    let bad = source.replace(r#"_package-version="4.0""#, r#"_package-version="4..0""#);
    assert_eq!(
        Stylesheet::compile(&bad).err().map(|e| e.code),
        Some("XTSE0020".into())
    );
}

#[test]
fn a_boolean_static_parameter_can_drive_a_shadow_attribute() {
    let source = r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
      <xsl:output method="text"/>
      <xsl:param name="on" static="yes" select="false()"/>
      <xsl:template match="/" _expand-text="{$on}">{1 + 1}</xsl:template>
    </xsl:stylesheet>"#;
    // Text value templates are off by default here, and on when the static parameter is true.
    assert_eq!(compile(source, &[]).transform("<r/>").unwrap(), "{1 + 1}");
    assert_eq!(
        compile(source, &[("on", ParameterValue::Boolean(true))])
            .transform("<r/>")
            .unwrap(),
        "2"
    );
}

#[test]
fn value_templates_may_contain_braces_in_their_expressions() {
    let sheet = |inner: &str| {
        rust_xslt::Stylesheet::compile(&format!(
            r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/><xsl:template match="/"><out xsl:expand-text="yes">{inner}</out></xsl:template></xsl:stylesheet>"#
        ))
        .and_then(|s| s.transform("<r/>"))
    };
    assert_eq!(
        sheet("{ let $f := function($a, $b) { $a + $b } return $f(1, 2) }").unwrap(),
        "3"
    );
    assert_eq!(
        sheet("{ map { 'k': 'v' }?k } and {'}'}").unwrap(),
        "v and }"
    );
}
