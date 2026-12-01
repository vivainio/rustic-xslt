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
