# Embedded HTML fragment dependencies

The worker embeds unbundled JavaScript source modules from **parse5 8.0.0**
(MIT) and **entities 6.0.1** (BSD-2-Clause). This provides context-sensitive
HTML fragment parsing and serialization without a JavaScript-to-native parser
binding. Metis still owns its DOM, event handling, layout and network broker.
No Node.js, npm, filesystem module loader, network import, bytecode bundle or
build-time download is needed to compile or run Metis.

`SOURCES.json` records every embedded module, its original package path and
SHA-256, plus pinned upstream npm tarball URLs and verified SHA-512 integrity.
The files are copied unchanged from those release packages. Type declarations,
source maps, CommonJS duplicates and unrelated entry points are omitted. Module
declaration order and the private bootstrap are in `../fragment_parser.rs`.
Original license files and package provenance accompany both dependencies;
`scripts/package.py` also includes their notices in binary archives.

Run `python3 scripts/verify_html_parser.py` for offline source integrity checks.
Use `--upstream` to additionally fetch the pinned release tarballs, verify their
integrity, and compare each embedded file byte-for-byte. This development check
does not parse or execute website content. Dependency updates require changing
the manifest, reviewing upstream changes and rerunning fragment, security and
memory checks; do not regenerate a runtime bundle in the source tree.

The upstream parser's conformance does not establish Metis DOM conformance.
Metis currently admits HTML-document innerHTML with bounded nodes/depth/text,
keeps inserted scripts inert, and leaves inserted inline event attributes
uncompiled until CSP admission can be implemented. XML fragment parsing,
outerHTML, insertAdjacentHTML, DOMParser and complete DOM/namespace behavior
remain separate work.

## Embedded URL parser

The worker also embeds the URL state machine from **whatwg-url 14.2.0** and
host normalization from **tr46 5.1.1** and **punycode 2.3.1**. All three use
the MIT license. The same manifest and upstream verifier cover the original
sources, including the Unicode mapping table. A private bootstrap in
`../url_parser.rs` supplies only the fixed source dependencies and Metis UTF-8
helpers. Page code gets the URL interface without a module loader.
