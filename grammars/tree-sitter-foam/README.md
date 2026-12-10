# tree-sitter-foam (in-tree)

OpenFOAM dictionary grammar, vendored from upstream rather than taken as a
dependency. Built only with the `foam` cargo feature.

- **Upstream**: https://github.com/FoamScience/tree-sitter-foam, commit
  `f72e493dadcca6a334c113b4cbaf864460541de4` (2026-08-30)
- **License**: MIT (see `LICENSE`) — same as ordo
- **ABI**: `LANGUAGE_VERSION 15`
- **Contents**: upstream's generated `src/parser.c` (345 KB, stored as is), its
  external scanner `src/scanner.c`, the `src/tree_sitter` headers they include,
  and `grammar.js` for provenance. `/build.rs` compiles both.

To update: from a fresh upstream checkout, copy `src/parser.c`,
`src/scanner.c`, `src/tree_sitter/` and `grammar.js`, record the commit above,
and re-run `cargo test --features foam --test foam`. Nothing here is edited by
hand.
