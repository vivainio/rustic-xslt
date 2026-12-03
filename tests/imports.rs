use rust_xslt::{Diagnostic, Stylesheet};
const HEAD: &str =
    r#"version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:f="urn:f""#;
fn module(name: &str) -> Result<String, Diagnostic> {
    let body = match name {
        "base.xsl" => {
            r#"<xsl:output method="text"/><xsl:variable name="v" select="'base'"/><xsl:template match="r">[base r:<xsl:apply-templates/>]</xsl:template><xsl:template match="b">base b</xsl:template><xsl:template name="hello">base hello</xsl:template><xsl:function name="f:who"><xsl:sequence select="'base'"/></xsl:function>"#
        }
        "mid.xsl" => {
            r#"<xsl:import href="base.xsl"/><xsl:variable name="v" select="'mid'"/><xsl:template match="r">[mid r:<xsl:apply-imports/>]</xsl:template><xsl:template name="hello">mid hello</xsl:template><xsl:function name="f:who"><xsl:sequence select="'mid'"/></xsl:function>"#
        }
        "cmap.xsl" => {
            r#"<xsl:character-map name="m"><xsl:output-character character="$" string="low"/></xsl:character-map>"#
        }
        "other.xsl" => r#"<xsl:template match="b">other b</xsl:template>"#,
        "late.xsl" => r#"<xsl:import href="other.xsl"/>"#,
        _ => {
            return Err(Diagnostic {
                code: "XTSE0165".into(),
                message: format!("cannot read {name}"),
                phase: "compile",
                line: 0,
                column: 0,
            });
        }
    };
    Ok(format!(r#"<xsl:stylesheet {HEAD}>{body}</xsl:stylesheet>"#))
}
fn run(main: &str, source: &str) -> Result<String, Diagnostic> {
    Stylesheet::compile_with_resolver(
        &format!(r#"<xsl:stylesheet {HEAD}>{main}</xsl:stylesheet>"#),
        &module,
    )?
    .transform(source)
}
#[test]
fn importing_modules_outrank_imported_ones() {
    let main = r#"<xsl:import href="base.xsl"/><xsl:template match="b">main b</xsl:template>"#;
    assert_eq!(run(main, "<r><b/></r>").unwrap(), "[base r:main b]");
    let chain = r#"<xsl:import href="mid.xsl"/>"#;
    assert_eq!(
        run(chain, "<r><b/></r>").unwrap(),
        "[mid r:[base r:base b]]"
    );
}
#[test]
fn imported_variables_functions_and_named_templates_are_overridden() {
    let main = r#"<xsl:import href="mid.xsl"/><xsl:template match="/"><xsl:value-of select="$v, f:who()"/><xsl:call-template name="hello"/></xsl:template>"#;
    assert_eq!(run(main, "<r/>").unwrap(), "mid midmid hello");
    let override_all = r#"<xsl:import href="mid.xsl"/><xsl:variable name="v" select="'main'"/><xsl:function name="f:who"><xsl:sequence select="'main'"/></xsl:function><xsl:template name="hello">main hello</xsl:template><xsl:template match="/"><xsl:value-of select="$v, f:who()"/><xsl:call-template name="hello"/></xsl:template>"#;
    assert_eq!(run(override_all, "<r/>").unwrap(), "main mainmain hello");
}
#[test]
fn later_imports_outrank_earlier_ones_and_include_shares_precedence() {
    let two = r#"<xsl:import href="base.xsl"/><xsl:import href="other.xsl"/>"#;
    assert_eq!(run(two, "<r><b/></r>").unwrap(), "[base r:other b]");
    let included = r#"<xsl:import href="base.xsl"/><xsl:include href="other.xsl"/>"#;
    assert_eq!(run(included, "<r><b/></r>").unwrap(), "[base r:other b]");
}
#[test]
fn same_precedence_conflicts_and_misplaced_imports_are_errors() {
    let conflict = r#"<xsl:variable name="x" select="1"/><xsl:variable name="x" select="2"/>"#;
    assert_eq!(run(conflict, "<r/>").unwrap_err().code, "XTSE0630");
    // XSLT 3.0 lifted the rule that imports come first; 2.0 stylesheets still have it.
    let late = r#"<xsl:template match="/"/><xsl:import href="base.xsl"/>"#;
    assert!(run(late, "<r/>").is_ok());
    let late_2 = format!(
        r#"<xsl:stylesheet version="2.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{late}</xsl:stylesheet>"#
    );
    assert_eq!(
        Stylesheet::compile_with_resolver(&late_2, &module)
            .err()
            .map(|e| e.code),
        Some("XTSE0200".into())
    );
    assert!(
        Stylesheet::compile(&format!(
            r#"<xsl:stylesheet {HEAD}><xsl:import href="base.xsl"/></xsl:stylesheet>"#
        ))
        .is_err()
    );
    let apply = r#"<xsl:template match="/"><xsl:apply-imports/></xsl:template>"#;
    assert!(run(apply, "<r/>").is_ok());
    let unknown = r#"<xsl:import href="missing.xsl"/>"#;
    assert_eq!(run(unknown, "<r/>").unwrap_err().code, "XTSE0165");
}

#[test]
fn imports_inside_included_modules_rank_below_the_including_module() {
    // late.xsl imports other.xsl; the include makes that import part of the main module.
    let nested = r#"<xsl:include href="late.xsl"/><xsl:output method="text"/>"#;
    assert_eq!(run(nested, "<r><b/></r>").unwrap(), "other b");
    let overridden = r#"<xsl:include href="late.xsl"/><xsl:output method="text"/><xsl:template match="b">main b</xsl:template>"#;
    assert_eq!(run(overridden, "<r><b/></r>").unwrap(), "main b");
}

fn package_module(name: &str) -> Result<String, Diagnostic> {
    let text = match name {
        "package:urn:base@*" | "package:urn:base@1.*" => {
            r#"<xsl:package name="urn:base" package-version="1.2.0" version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
                 <xsl:template name="greet" visibility="public">hello from base</xsl:template>
                 <xsl:template name="secret" visibility="private">private</xsl:template>
               </xsl:package>"#
        }
        _ => {
            return Err(Diagnostic {
                code: "XTSE3000".into(),
                message: format!("no package {name}"),
                phase: "compile",
                line: 0,
                column: 0,
            });
        }
    };
    Ok(text.to_owned())
}
fn run_package(body: &str, options: rust_xslt::TransformOptions) -> Result<String, Diagnostic> {
    Stylesheet::compile_with_resolver(
        &format!(
            r#"<xsl:package name="urn:main" version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:output method="text"/>{body}</xsl:package>"#
        ),
        &package_module,
    )?
    .transform_with_options("<r/>", &options)
}

#[test]
fn use_package_loads_a_package_by_name_and_version() {
    let main = r#"<xsl:use-package name="urn:base" package-version="1.*"/>
        <xsl:template name="main" visibility="public"><xsl:call-template name="greet"/></xsl:template>"#;
    let options = rust_xslt::TransformOptions {
        initial_template: Some("main".into()),
        ..Default::default()
    };
    assert_eq!(run_package(main, options).unwrap(), "hello from base");
}
#[test]
fn use_package_overrides_apply_to_the_used_package_too() {
    let main = r#"<xsl:use-package name="urn:base"><xsl:override><xsl:template name="greet" visibility="public">overridden</xsl:template></xsl:override></xsl:use-package>
        <xsl:template name="main" visibility="public"><xsl:call-template name="greet"/></xsl:template>"#;
    let options = rust_xslt::TransformOptions {
        initial_template: Some("main".into()),
        ..Default::default()
    };
    assert_eq!(run_package(main, options).unwrap(), "overridden");
}
#[test]
fn a_missing_package_and_a_non_public_initial_template_are_errors() {
    let missing = r#"<xsl:use-package name="urn:absent"/>"#;
    assert_eq!(
        run_package(missing, Default::default()).unwrap_err().code,
        "XTSE3000"
    );
    let private = r#"<xsl:template name="main">x</xsl:template>"#;
    let options = rust_xslt::TransformOptions {
        initial_template: Some("main".into()),
        ..Default::default()
    };
    assert_eq!(run_package(private, options).unwrap_err().code, "XTDE0040");
}

fn package_error(attrs: &str, body: &str) -> String {
    match Stylesheet::compile_with_resolver(
        &format!(
            r#"<xsl:package name="urn:main" version="3.0" {attrs} xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:package>"#
        ),
        &package_module,
    ) {
        Ok(_) => panic!("expected a static error"),
        Err(error) => error.code,
    }
}

#[test]
fn package_versions_are_validated() {
    for version in ["1.", "34..99", "-5", "34E9", "", "invalid"] {
        assert_eq!(
            package_error(&format!(r#"package-version="{version}""#), ""),
            "XTSE0020",
            "{version}"
        );
    }
    for version in ["1", "1.0.0", "1.0-alpha", "42.3.0"] {
        assert!(
            Stylesheet::compile_with_resolver(
                &format!(
                    r#"<xsl:package name="urn:main" version="3.0" package-version="{version}" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"/>"#
                ),
                &package_module
            )
            .is_ok(),
            "{version}"
        );
    }
    // A version range nothing can satisfy matches no package.
    assert_eq!(
        package_error(
            "",
            r#"<xsl:use-package name="urn:base" package-version="'1.0.0'"/>"#
        ),
        "XTSE3000"
    );
}
#[test]
fn override_may_contain_only_overriding_declarations() {
    for content in [
        "text",
        "<lre/>",
        r#"<xsl:key name="k" match="x" use="."/>"#,
        r#"<xsl:mode name="m"/>"#,
    ] {
        let body = format!(
            r#"<xsl:use-package name="urn:base"><xsl:override>{content}</xsl:override></xsl:use-package>"#
        );
        assert_eq!(package_error("", &body), "XTSE0010", "{content}");
    }
}

#[test]
fn packages_must_declare_the_modes_they_use() {
    // A matching template uses the unnamed mode, which the package must declare.
    assert_eq!(
        package_error("", r#"<xsl:template match="/">x</xsl:template>"#),
        "XTSE3085"
    );
    assert_eq!(
        package_error(
            "",
            r#"<xsl:mode name="a"/><xsl:template match="/"><xsl:apply-templates mode="b"/></xsl:template><xsl:mode/>"#
        ),
        "XTSE3085"
    );
    let ok = [
        r#"<xsl:mode/><xsl:template match="/">x</xsl:template>"#,
        // A named-only template is in no mode.
        r#"<xsl:template name="n">x</xsl:template>"#,
    ];
    for body in ok {
        assert!(
            Stylesheet::compile_with_resolver(
                &format!(
                    r#"<xsl:package name="urn:main" version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:package>"#
                ),
                &package_module
            )
            .is_ok(),
            "{body}"
        );
    }
    assert!(
        Stylesheet::compile_with_resolver(
            r#"<xsl:package name="urn:main" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:template match="/">x</xsl:template></xsl:package>"#,
            &package_module
        )
        .is_ok()
    );
}

fn run_with_initial(body: &str) -> Result<String, Diagnostic> {
    run_package(
        body,
        rust_xslt::TransformOptions {
            initial_template: Some("main".into()),
            ..Default::default()
        },
    )
}

#[test]
fn abstract_components_fail_only_when_used() {
    let declarations = r#"<xsl:mode on-no-match="deep-skip"/>
        <xsl:template name="t" visibility="abstract"/>
        <xsl:function name="f:f" xmlns:f="urn:f" visibility="abstract" as="xs:integer" xmlns:xs="http://www.w3.org/2001/XMLSchema"><xsl:param name="p"/></xsl:function>
        <xsl:variable name="v" visibility="abstract" as="xs:integer" xmlns:xs="http://www.w3.org/2001/XMLSchema"/>
        <xsl:variable name="dependent" select="$v + 1"/>"#;
    // Declaring and not using them is fine, even though a global depends on an abstract one.
    let quiet = run_with_initial(&format!(
        r#"{declarations}<xsl:template name="main" visibility="public">ok</xsl:template>"#
    ));
    assert!(quiet.is_ok(), "{quiet:?}");
    // A symbolic reference to an abstract template is a static error in an executed package.
    let called = format!(
        r#"{declarations}<xsl:template name="main" visibility="public"><xsl:call-template name="t"/></xsl:template>"#
    );
    assert_eq!(run_with_initial(&called).unwrap_err().code, "XTSE3080");
    for use_it in [
        r#"<xsl:value-of select="f:f(1)" xmlns:f="urn:f"/>"#,
        r#"<xsl:value-of select="$v"/>"#,
        r#"<xsl:value-of select="$dependent"/>"#,
    ] {
        let body = format!(
            r#"{declarations}<xsl:template name="main" visibility="public">{use_it}</xsl:template>"#
        );
        assert_eq!(
            run_with_initial(&body).unwrap_err().code,
            "XTDE3052",
            "{use_it}"
        );
    }
}

fn expose_error(declarations: &str, expose: &str) -> Result<(), String> {
    match Stylesheet::compile_with_resolver(
        &format!(
            r#"<xsl:package name="urn:main" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:p="urn:p">{declarations}{expose}</xsl:package>"#
        ),
        &package_module,
    ) {
        Ok(_) => Ok(()),
        Err(error) => Err(error.code),
    }
}

#[test]
fn expose_names_must_match_declared_components_of_that_kind() {
    let decls = r#"<xsl:variable name="v" select="0"/><xsl:template name="t">0</xsl:template>
        <xsl:function name="p:f"><xsl:param name="x"/><xsl:sequence select="0"/></xsl:function>"#;
    assert!(
        expose_error(
            decls,
            r#"<xsl:expose component="variable" names="v" visibility="public"/>"#
        )
        .is_ok()
    );
    assert!(
        expose_error(
            decls,
            r#"<xsl:expose component="function" names="p:f#1" visibility="public"/>"#
        )
        .is_ok()
    );
    for expose in [
        // Not declared, wrong kind, wrong arity, an arity on a template.
        r#"<xsl:expose component="variable" names="nope" visibility="public"/>"#,
        r#"<xsl:expose component="template" names="v" visibility="public"/>"#,
        r#"<xsl:expose component="function" names="p:f#2" visibility="public"/>"#,
        r#"<xsl:expose component="template" names="t#0" visibility="public"/>"#,
    ] {
        assert_eq!(
            expose_error(decls, expose),
            Err("XTSE3020".into()),
            "{expose}"
        );
    }
}
#[test]
fn expose_can_only_reduce_a_declared_visibility() {
    let declared = r#"<xsl:template name="t" visibility="private">0</xsl:template>
        <xsl:template name="u" visibility="final">0</xsl:template>"#;
    for (names, visibility, code) in [
        ("t", "public", "XTSE3010"),
        ("t", "final", "XTSE3010"),
        ("u", "public", "XTSE3010"),
    ] {
        let expose = format!(
            r#"<xsl:expose component="template" names="{names}" visibility="{visibility}"/>"#
        );
        assert_eq!(
            expose_error(declared, &expose),
            Err(code.into()),
            "{names} {visibility}"
        );
    }
    // A wildcard leaves components it cannot raise alone, and an undeclared visibility may be set.
    assert!(
        expose_error(
            declared,
            r#"<xsl:expose component="template" names="*" visibility="public"/>"#
        )
        .is_ok()
    );
    assert!(
        expose_error(
            r#"<xsl:template name="v">0</xsl:template>"#,
            r#"<xsl:expose component="template" names="v" visibility="public"/>"#
        )
        .is_ok()
    );
}
#[test]
fn only_a_component_declared_abstract_can_be_exposed_abstract() {
    // No declared visibility: XTSE3025. A declared one: XTSE3010.
    assert_eq!(
        expose_error(
            r#"<xsl:template name="t">0</xsl:template>"#,
            r#"<xsl:expose component="template" names="t" visibility="abstract"/>"#
        ),
        Err("XTSE3025".into())
    );
    assert_eq!(
        expose_error(
            r#"<xsl:template name="t" visibility="public">0</xsl:template>"#,
            r#"<xsl:expose component="template" names="t" visibility="abstract"/>"#
        ),
        Err("XTSE3010".into())
    );
}

fn lib_module(name: &str) -> Result<String, Diagnostic> {
    let body = match name {
        "package:urn:lib@*" => {
            r#"<xsl:package name="urn:lib" package-version="1.0" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
                 <xsl:template name="open" visibility="public">open</xsl:template>
                 <xsl:template name="closed" visibility="private">closed</xsl:template>
                 <xsl:template name="sealed" visibility="final">sealed</xsl:template>
                 <xsl:template name="shared" visibility="public">lib-shared</xsl:template>
               </xsl:package>"#
        }
        "package:urn:other@*" => {
            r#"<xsl:package name="urn:other" package-version="1.0" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
                 <xsl:template name="shared" visibility="public">other-shared</xsl:template>
               </xsl:package>"#
        }
        "package:urn:sig@*" => {
            r#"<xsl:package name="urn:sig" package-version="1.0" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f">
                 <xsl:template name="t" as="xs:string" visibility="public">
                   <xsl:param name="a" as="xs:string"/>
                   <xsl:param name="tun" tunnel="yes" as="xs:integer" required="no" select="0"/>
                   <xsl:sequence select="$a"/>
                 </xsl:template>
                 <xsl:function name="f:g" as="xs:integer" visibility="public">
                   <xsl:param name="x" as="xs:integer"/>
                   <xsl:sequence select="$x"/>
                 </xsl:function>
               </xsl:package>"#
        }
        _ => {
            return Err(Diagnostic {
                code: "XTSE3000".into(),
                message: format!("no package {name}"),
                phase: "compile",
                line: 0,
                column: 0,
            });
        }
    };
    Ok(body.to_owned())
}
fn sig_error(over: &str) -> Result<(), String> {
    lib_error(&format!(
        r#"<xsl:use-package name="urn:sig"><xsl:override>{over}</xsl:override></xsl:use-package>"#
    ))
}
fn lib_error(body: &str) -> Result<(), String> {
    match Stylesheet::compile_with_resolver(
        &format!(
            r#"<xsl:package name="urn:main" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:package>"#
        ),
        &lib_module,
    ) {
        Ok(_) => Ok(()),
        Err(error) => Err(error.code),
    }
}

#[test]
fn overrides_must_target_overridable_components() {
    let over = |name: &str| {
        format!(
            r#"<xsl:use-package name="urn:lib"><xsl:override><xsl:template name="{name}">x</xsl:template></xsl:override></xsl:use-package>"#
        )
    };
    assert!(lib_error(&over("open")).is_ok());
    assert_eq!(lib_error(&over("closed")), Err("XTSE3060".into()));
    assert_eq!(lib_error(&over("sealed")), Err("XTSE3060".into()));
    assert_eq!(lib_error(&over("nothing")), Err("XTSE3058".into()));
}
#[test]
fn declaring_an_exposed_component_outside_override_conflicts() {
    assert_eq!(
        lib_error(r#"<xsl:use-package name="urn:lib"/><xsl:template name="open">x</xsl:template>"#),
        Err("XTSE3050".into())
    );
    // A private component of the used package is invisible, so it does not clash.
    assert!(
        lib_error(
            r#"<xsl:use-package name="urn:lib"/><xsl:template name="closed">x</xsl:template>"#
        )
        .is_ok()
    );
}
#[test]
fn accepting_a_name_the_same_use_package_overrides_is_an_error() {
    let source = |names: &str| {
        format!(
            r#"<xsl:use-package name="urn:lib"><xsl:accept component="template" names="{names}" visibility="final"/><xsl:override><xsl:template name="open">x</xsl:template></xsl:override></xsl:use-package>"#
        )
    };
    assert_eq!(lib_error(&source("open")), Err("XTSE3051".into()));
    // Wildcards and other names are fine.
    assert!(lib_error(&source("*")).is_ok());
    assert!(lib_error(&source("shared")).is_ok());
}
#[test]
fn two_packages_exporting_one_name_conflict_unless_one_is_accepted_hidden() {
    assert_eq!(
        lib_error(r#"<xsl:use-package name="urn:lib"/><xsl:use-package name="urn:other"/>"#),
        Err("XTSE3050".into())
    );
    assert!(
        lib_error(
            r#"<xsl:use-package name="urn:lib"/>
               <xsl:use-package name="urn:other"><xsl:accept component="template" names="shared" visibility="hidden"/></xsl:use-package>"#
        )
        .is_ok()
    );
    // xsl:accept can only make a component less visible.
    assert_eq!(
        lib_error(
            r#"<xsl:use-package name="urn:lib"><xsl:accept component="template" names="closed" visibility="public"/></xsl:use-package>"#
        ),
        Err("XTSE3040".into())
    );
}
#[test]
fn a_package_used_twice_is_loaded_once() {
    assert!(
        lib_error(r#"<xsl:use-package name="urn:lib"/><xsl:use-package name="urn:lib"/>"#).is_ok()
    );
}

#[test]
fn an_override_must_keep_the_overridden_signature() {
    let head = r#"xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:f="urn:f""#;
    let ok = |body: &str| {
        sig_error(&format!(
            r#"<xsl:template name="t" as="xs:string" {head}>{body}</xsl:template>"#
        ))
    };
    // The same parameter, an omitted optional tunnel parameter, an added optional one.
    assert!(ok(r#"<xsl:param name="a" as="xs:string"/>"#).is_ok());
    assert!(
        ok(r#"<xsl:param name="a" as="xs:string"/><xsl:param name="more" select="1"/>"#).is_ok()
    );
    assert!(ok(r#"<xsl:param name="a" as="xs:string"/><xsl:param name="tun" tunnel="yes" as="xs:integer" select="1"/>"#).is_ok());
    for bad in [
        // A changed parameter type, an omitted parameter, an added required parameter, a tunnel
        // parameter of the wrong type, or one that was an ordinary parameter.
        r#"<xsl:param name="a" as="xs:integer"/>"#,
        "",
        r#"<xsl:param name="a" as="xs:string"/><xsl:param name="r" required="yes"/>"#,
        r#"<xsl:param name="a" as="xs:string"/><xsl:param name="tun" tunnel="yes" as="xs:string"/>"#,
        r#"<xsl:param name="a" as="xs:string" tunnel="yes"/>"#,
    ] {
        assert_eq!(ok(bad), Err("XTSE3070".into()), "{bad}");
    }
    // The result type must match too, and function parameters are positional.
    assert_eq!(
        sig_error(&format!(
            r#"<xsl:template name="t" as="xs:integer" {head}><xsl:param name="a" as="xs:string"/></xsl:template>"#
        )),
        Err("XTSE3070".into())
    );
    assert!(sig_error(&format!(r#"<xsl:function name="f:g" as="xs:integer" {head}><xsl:param name="renamed" as="xs:integer"/>1</xsl:function>"#)).is_ok());
    assert_eq!(
        sig_error(&format!(
            r#"<xsl:function name="f:g" as="xs:integer" {head}><xsl:param name="x" as="xs:string"/>1</xsl:function>"#
        )),
        Err("XTSE3070".into())
    );
}

#[test]
fn an_import_may_follow_use_package_declarations() {
    // xsl:use-package, like xsl:include, does not end the section where xsl:import may appear.
    let ok = lib_error(r#"<xsl:use-package name="urn:lib"/><xsl:import href="late.xsl"/>"#);
    // late.xsl is not available to lib_module, but the error is a missing module, not misplacement.
    assert_ne!(ok, Err("XTSE0200".into()));
}

#[test]
fn use_package_is_not_allowed_in_an_imported_module() {
    let resolver = |name: &str| -> Result<String, Diagnostic> {
        match name {
            "lib.xsl" => Ok(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:use-package name="urn:lib"/></xsl:stylesheet>"#.into()),
            other => lib_module(other),
        }
    };
    let compile = |relation: &str| {
        Stylesheet::compile_with_resolver(
            &format!(r#"<xsl:stylesheet version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:{relation} href="lib.xsl"/></xsl:stylesheet>"#),
            &resolver,
        )
        .err()
        .map(|e| e.code)
    };
    assert_eq!(compile("import"), Some("XTSE3008".into()));
    // An included module is part of the including one, so it may use packages.
    assert_ne!(compile("include"), Some("XTSE3008".into()));
}

#[test]
fn package_version_ranges_accept_lists_and_intervals() {
    let code = |spec: &str| {
        Stylesheet::compile_with_resolver(
            &format!(
                r#"<xsl:package name="urn:main" version="3.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform"><xsl:use-package name="urn:base" package-version="{spec}"/></xsl:package>"#
            ),
            &package_module,
        )
        .err()
        .map(|e| e.code)
    };
    // Valid syntax is never XTSE0020; broken syntax always is.
    for fine in [
        "1.0.0, 2.0",
        "1.5 to 2.5",
        "2.0.0-a to 2.0.0-gamma",
        "1.5+",
        "*",
    ] {
        assert_ne!(code(fine), Some("XTSE0020".into()), "{fine}");
    }
    for broken in [
        "TotallyInvalid",
        "-3.6",
        "-alpha",
        "2.0.0-alpha:beta",
        "to 1.5",
        "1,,2",
    ] {
        assert_eq!(code(broken), Some("XTSE0020".into()), "{broken}");
    }
}

#[test]
fn overriding_template_rules_must_name_a_mode() {
    for (attrs, expected) in [
        (r##"match="a" mode="#all""##, "XTSE3440"),
        (r##"match="a" mode="#unnamed""##, "XTSE3440"),
        (r##"match="a" mode="#default""##, "XTSE3440"),
        (r#"match="a""#, "XTSE3440"),
        (r#"match="a" mode="m""#, ""),
        (r#"name="t""#, ""),
    ] {
        let body = format!(
            r#"<xsl:use-package name="urn:base"><xsl:override><xsl:template {attrs}/></xsl:override></xsl:use-package>"#
        );
        let code = Stylesheet::compile_with_resolver(
            &format!(
                r#"<xsl:package name="urn:main" version="3.0" declared-modes="no" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">{body}</xsl:package>"#
            ),
            &package_module,
        )
        .err()
        .map(|e| e.code)
        .unwrap_or_default();
        // Only the mode rule is under test: later override checks may still object.
        assert_eq!(
            code == "XTSE3440",
            expected == "XTSE3440",
            "{attrs}: {code}"
        );
    }
}

#[test]
fn a_character_map_overrides_an_imported_one_of_the_same_name() {
    let main = |extra: &str| {
        format!(
            r#"<xsl:import href="cmap.xsl"/><xsl:output method="xml" omit-xml-declaration="yes" use-character-maps="m"/><xsl:character-map name="m"><xsl:output-character character="$" string="high"/></xsl:character-map>{extra}<xsl:template match="/"><o>$</o></xsl:template>"#
        )
    };
    assert_eq!(
        run(&main(""), "<r/>").unwrap(),
        "<o xmlns:f=\"urn:f\">high</o>"
    );
    // Two maps with the same name and the same precedence still collide.
    let duplicate = main(
        r#"<xsl:character-map name="m"><xsl:output-character character="$" string="x"/></xsl:character-map>"#,
    );
    assert_eq!(run(&duplicate, "<r/>").unwrap_err().code, "XTSE1580");
}

#[test]
fn expose_reports_a_visibility_increase_before_a_missing_name_and_bad_prefixes_are_xtse0020() {
    let declared = r#"<xsl:variable name="v" select="0" visibility="private"/>"#;
    // The same rule raises v's visibility and names a missing component: the raise is reported.
    assert_eq!(
        expose_error(
            declared,
            r#"<xsl:expose component="variable" names="v missing" visibility="public"/>"#
        ),
        Err("XTSE3010".into())
    );
    assert_eq!(
        expose_error(
            declared,
            r#"<xsl:expose component="variable" names="nope:*" visibility="public"/>"#
        ),
        Err("XTSE0020".into())
    );
}

#[test]
fn expose_with_component_star_cannot_name_specific_components() {
    let declared = r#"<xsl:variable name="v" select="0" visibility="private"/>"#;
    // Reported even though an earlier rule would otherwise raise XTSE3010.
    assert_eq!(
        expose_error(
            declared,
            r#"<xsl:expose component="variable" names="v" visibility="public"/>
               <xsl:expose component="*" names="v" visibility="private"/>"#
        ),
        Err("XTSE3022".into())
    );
}
