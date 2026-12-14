# Open code-health items

- `bin/apted_only_benchmark.rs` and `bin/benchmark_diff_pairs.rs` both define `read_pairs_csv`,
  `open_repo` and `blob_content`; share them (the CSV writers must stay byte-identical).
- `test/helper.rs`: `was_node_added/deleted` and `was_tree_added/deleted` differ only in key order.
- `bin/human_solver/tests.rs` (9,275 lines): lift the shared fixtures into their own module, then
  move tests beside their code.
- `std::HashSet` (SipHash) remains inline in `diff/nodes.rs`, `diff/text/{render_options,
  trailing_whitespace}.rs` and the content decoders; none is in a hot loop (2026-12-14).
- `ASTMappingReason::OptimalIDU` is never produced by a pass; drop it with the next benchmark CSV
  regeneration.
- No tests: `bin/benchmark_other/{bdiff,git,nvim}.rs`, `stats/git.rs`, `tui/events.rs`,
  `tui/actions.rs`.
