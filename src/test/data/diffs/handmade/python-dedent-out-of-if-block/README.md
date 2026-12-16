# Sample provenance

- **Repository:** None. Reported as a bug by a user.
- **Issue:** https://github.com/ivankovic/omnidiff/issues/147
- **Research dataset:** Handmade

`before.*.test`/`after.*.test` in this directory are the minimal equivalent example given in the
issue above, copied verbatim: `send('done')` dedented out of an `if active:` block, which changes
what the function does (with `active=False` the old function sends nothing, the new one sends
`done`) while the text stays the same token for token. OmniDiff v0.7.0 called it "Whitespace
changes only" and painted nothing.
