# Working in wirrel

## Code style
- Keep comments minimal. Prefer clear names over prose; comment only the
  non-obvious "why", not the "what".
- Keep unit tests minimal. Cover core behavior and interesting edge cases;
  don't enumerate trivial variations.
- `git.rs` and `grammars.rs` are the only I/O boundaries, besides `main.rs`
  reading sources and writing the demo. `model`, `commits`, `markdown`,
  `highlight`, `diff`, `view`, and `demo` stay pure so they're testable with
  hand-built fixtures (a grammar crate as a dev-dependency stands in for a
  loaded one).
- wirrel has no opinions about HTML beyond article bodies. `view::Site` is the
  contract with a site's own generator; `demo` is a toy consumer of it, and
  reads nothing else.
