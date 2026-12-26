// Declare fixed parser sources inside one closure. The CommonJS names only
// resolve to embedded modules and are unavailable to document scripts.
pub(super) fn install(ctx: rquickjs::Ctx<'_>) -> rquickjs::Result<()> {
    let mut source = String::from(
        "((TextEncoder, TextDecoder, mappingTable) => {\n'use strict';\n\
         const modules=Object.create(null), cache=Object.create(null);\n",
    );
    for (name, code) in [
        (
            "punycode/punycode.js",
            include_str!("vendor/punycode/punycode.js"),
        ),
        (
            "tr46/lib/regexes.js",
            include_str!("vendor/tr46/lib/regexes.js"),
        ),
        (
            "tr46/lib/statusMapping.js",
            include_str!("vendor/tr46/lib/statusMapping.js"),
        ),
        ("tr46/index.js", include_str!("vendor/tr46/index.js")),
        (
            "whatwg-url/lib/infra.js",
            include_str!("vendor/whatwg-url/lib/infra.js"),
        ),
        (
            "whatwg-url/lib/encoding.js",
            include_str!("vendor/whatwg-url/lib/encoding.js"),
        ),
        (
            "whatwg-url/lib/percent-encoding.js",
            include_str!("vendor/whatwg-url/lib/percent-encoding.js"),
        ),
        (
            "whatwg-url/lib/url-state-machine.js",
            include_str!("vendor/whatwg-url/lib/url-state-machine.js"),
        ),
    ] {
        source.push_str("modules[");
        source.push_str(&format!("{name:?}"));
        source.push_str("] = (module, require) => {\n");
        source.push_str(code);
        source.push_str("\n};\n");
    }
    source.push_str(include_str!("url_parser_bootstrap.js"));
    let factory: rquickjs::Function = ctx.eval(source)?;
    let globals = ctx.globals();
    globals.set(
        "__metisURLMappingTable",
        include_str!("vendor/tr46/lib/mappingTable.json"),
    )?;
    globals.set("__metisURLParserFactory", factory)
}
