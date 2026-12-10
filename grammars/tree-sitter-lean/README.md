# tree-sitter-lean (in-tree)

Lean 4 grammar, vendored from upstream rather than taken as a dependency: the
only Lean grammars on crates.io are third-party repackagings. Built only with
the `lean` cargo feature.

- **Upstream**: https://github.com/Julian/tree-sitter-lean, commit
  `eb87b4b1387e7962652075f5d1506119a8dfdea4` (2026-12-01)
- **License**: MIT (see `LICENSE`) — same as ordo
- **ABI**: `LANGUAGE_VERSION 15`
- **Contents**: upstream's generated `src/parser.c`, stored as
  `src/parser.c.zst` (`zstd -19`; 46.8 MB raw would exceed crates.io's package
  limit), its external scanner `src/scanner.c`, the `src/tree_sitter` headers
  they include, and `grammar.js` for provenance. `/build.rs` inflates the
  parser into `OUT_DIR` and compiles both.

To update: from a fresh upstream checkout, copy `src/scanner.c`,
`src/tree_sitter/` and `grammar.js`, run `zstd -19 src/parser.c -o
src/parser.c.zst`, record the commit above, and re-run
`cargo test --features lean --test lean`. Nothing here is edited by hand.
