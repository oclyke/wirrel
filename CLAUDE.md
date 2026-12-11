# Working in wirrel

## Code style
- Keep comments minimal. Prefer clear names over prose; comment only the
  non-obvious "why", not the "what".
- Keep unit tests minimal. Cover core behavior and interesting edge cases;
  don't enumerate trivial variations.
- `git.rs` and `grammars.rs` are the only I/O boundaries, besides `main.rs`
  reading sources. `model`, `commits`, `markdown`, `highlight`, `diff`, and
  `view` stay pure so they're testable with hand-built fixtures (a grammar
  crate as a dev-dependency stands in for a loaded one).
- wirrel has no opinions about HTML beyond article bodies. `view::Site`, as
  printed by `wirrel data`, is the contract with a site's own generator. The
  `demo/` crate is a separate toy consumer: it runs `wirrel data` and reads
  nothing else of wirrel (the library is only its dev-dependency, to check the
  contract round-trips).
