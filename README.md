# wirrel

Tool behind the [gnostinomicon](https://notes.oclyke.dev) — a body of notes
managed as a git history of conventional commits. wirrel reads that history and
hands a site generator everything it needs to publish it; the generator decides
what the pages look like.

I designed this tool to solve a big problem for myself; the fear of publishing in-progress work.

Now I can write in the moment, see how my understanding changes over time, link articles together, and never worry about organization.

Each `create:` commit assigns an article a stable numeric id (its create-order);
`update:` and `move:` commits evolve it, and a `delete:` commit retires it for
good — its id is never reassigned. An article is exactly one markdown file,
so a `create:` commit adds exactly one. Because the id is a permanent handle,
links survive renames: source files reference articles by `/id/N/`, `data`
resolves them to pretty slug URLs, and `redirects` emits the id permalink map. Slugs are
not permalinks — an address an article has moved away from gets a tombstone page
saying so, without forwarding. Articles sit in folders — `games/skull.md` is
`/article/games/skull/` — and a folder's `index.md` makes the folder itself an
article, `/article/<folder>/`.

Every folder is one or the other: a plain folder that organizes articles, or
an article. Nothing sits beneath an article — not beneath a folder's
`index.md`, not beneath `foo.md` beside a `foo/` folder, and not beneath a root
`index.md` — so no article's address is ever the prefix of another's. `check`
judges this on the tree as it stands, so history that once broke the rule
still builds; moving the inner article out fixes it.

## Generating a site

```sh
wirrel data > site.json         # everything a generator needs
your-generator site.json dist   # lays the pages out however it likes
wirrel verify dist              # every promised page is there
```

`wirrel data` prints the site as JSON (see [Commands](#commands) for its
fields): articles with their bodies already rendered, every change and commit
with its parsed diff, the file tree, the redirect map, and `pages` — every page
the site has promised to answer, each with the `url` it answers at, the `file`
to write, and a `kind` saying what belongs there. Every URL comes resolved, so
a generator never builds one itself. A generator writes a page for each entry in
`pages`, and `wirrel verify` fails a site missing any of them.

| kind | at | what it should say |
| --- | --- | --- |
| `index` | `/` | the front door |
| `changelog` | `/changelog/` | every create, update, move and delete |
| `articles-by-id` | `/articles/by-id/` | every article, id order, deleted ones too |
| `article` | `/article/<slug>/` | the article: `body_html` |
| `id-stub` | `/articles/by-id/<n>/` | nothing but the way to `to`: a refresh, a link, and a canonical naming `to`, so the permalink never competes with the article |
| `article-changes` | `/changes/by-id/<n>/` | one article's history |
| `deleted-article` | `/articles/by-id/<n>/` | that the article was deleted, and where its history is |
| `tombstone` | `/article/<slug>/` | that an article left here (`departure`: `moved` or `deleted`), never where it went |
| `commit` | `/changes/by-sha/<sha>/` | one commit: its message and diff |
| `not-found` | `/404.html` | that nothing is here |

The dead ends (`deleted-article`, `tombstone`, `not-found`) are worth a
`noindex`. Anything else is the generator's: navigation, styles, scripts, extra
pages.

### The demo

`demo/` is a deliberately bare generator, a separate binary that knows wirrel
only through `wirrel data`. It runs wirrel on a repo you point it at, writes
every page, links `/assets/style.css`, and copies the assets directory to
`/assets/`:

```sh
cargo build                                 # builds wirrel and wirrel-demo
target/debug/wirrel-demo --repo ~/notes --out dist
target/debug/wirrel --repo ~/notes verify dist
```

It uses the `wirrel` built beside it, else the one on the `PATH`; `--wirrel`
(or `WIRREL_BIN`) names another. The repo must pass `wirrel check`.

## Addresses

| address | what |
| --- | --- |
| `/` | the index |
| `/article/<slug>/` | an article, or a tombstone at a slug one moved away from or was deleted at |
| `/articles/by-id/` | every article, id order; deleted ones struck through |
| `/articles/by-id/<n>/` | the id permalink; a stub pointing at the article, or a deletion notice |
| `/changelog/` | every create, update, move and delete |
| `/changes/by-id/<n>/` | one article's history |
| `/changes/by-sha/<sha>/` | one commit: its description and diff |
| `/404.html` | everything else |

A free-form slug appears in exactly one place — the tail of `/article/` — and
nothing is generated beneath it. Every other address is keyed by an id, a sha,
or a fixed word, so no article can contest a generated one: a `changelog.md`
routes to `/article/changelog/`, never `/changelog/`. That leaves no reserved
names for an author to avoid.

The scheme carries no version segment. Changing it again would break inbound
links rather than run two schemes side by side — a deliberate trade, taken
because `routes.rs` holds every URL the site emits, so a re-cut is one file.

Every id permalink is a page of its own (an `id-stub`), so ids resolve on a host
that can't be told about redirects; `redirects` emits the same mapping for hosts that
can serve a real one.

An article's changes page is keyed by id rather than hung under the article, and
has to be: `/article/<slug>/changes/` would be ambiguous with an article whose
slug is `<slug>/changes`, and a slug's tail is the author's to name.

## Assets

The assets directory (`--assets`, default `./assets`) holds the files that
aren't articles. It is exempt from the article root's markdown-only rule, which
matters only if the two overlap; the default layout keeps them apart. wirrel
does nothing else with it: a generator copies whatever it likes (the demo copies
it verbatim to `/assets/`).

## Frontmatter

An article may open with a `---` fenced metadata block of flat `key: value`
lines. It is metadata, not content, so it never reaches the rendered page.

```markdown
---
title: Choosing a Direction
---
```

`title` identifies the article: it is the `title` in `data`, and what
`wirrel link` searches. Without one, the slug (from the file path) stands
in. It is not content: the article body renders exactly as written, with no
heading injected, and headings in the body are never read as the title.
Unrecognized keys are ignored.

## Code blocks

Add `copy` to a fence's info string to mark the block for a copy button:

````markdown
```sh copy
cargo install wirrel
```
````

The flag is stripped before rendering, so the language stays first and GitHub
still highlights the fence. The block renders as
`<div class="copyable"><pre>…</pre></div>`; the button itself is the site's to
add, typically from a script that appends one to each `.copyable` once the page
has a clipboard.

## Footnotes

Footnotes use the usual syntax — `[^name]` in the text, `[^name]: …` anywhere
in the article — and render GitHub-style: numbered in order of first mention,
gathered under a rule at the end of the article in that order, each linking
back to where it was mentioned. A definition nothing mentions is dropped.

A reference renders as `<sup class="footnote-reference" id="fnref-name">` around
a link to the note (two on one word are comma-separated, so they don't read as
one number); the notes are an `<ol>` in `<section class="footnotes">`, after an
`<hr>`, each `<li id="fn-name">` ending in a `.footnote-backref` link per
reference. The look is the site's stylesheet's.

## Math

Math uses GitHub's syntax, so the article source renders the same there:
LaTeX in a code span wrapped in dollars is inline, and a `math` fence is a
block.

````markdown
Pythagoras: $`a^2 + b^2 = c^2`$

```math
\int_0^1 x\,dx = \frac{1}{2}
```
````

Only a `$` touching a code span opens math, so a bare `$` is always a dollar
sign (`$5-$10` stays prose), and the LaTeX, being code, is never read as
markdown: `_`, `*`, and `\\` reach it intact.

It is typeset to MathML at build time by
[pulldown-latex](https://github.com/carloskiki/pulldown-latex), so pages need
no script: browsers draw `<math>` natively. Each equation carries its source as
an `application/x-tex` annotation. Malformed LaTeX renders as an inline
`<merror>` showing the problem and `check` warns about it; it never fails the
build. A `math` fence is never a code block — to show LaTeX source, label the
fence `latex`. A site wanting a dedicated math font sets it on `math` in its
stylesheet.

## Syntax highlighting

Fenced code is highlighted at build time with
[tree-sitter](https://tree-sitter.github.io/tree-sitter/) grammars loaded from
the grammars directory (`--grammars`, default `./grammars`). Languages are
plugins: wirrel carries the tree-sitter runtime but no grammars, so it doesn't
grow with each one. A fence whose language no grammar covers renders plain, as
does every fence when the directory is absent.

Each grammar is a directory named for it:

```text
grammars/rust/
  parser.dylib            # parser.so on Linux, parser.dll on Windows
  queries/highlights.scm  # plus injections.scm and locals.scm, if it has them
  tree-sitter.json        # optional; its injection-regex adds aliases
```

The directory name is the grammar's name: it's what a fence matches first, and
the parser must export `tree_sitter_<name>`. To add one, from a checkout of the
grammar's repo:

```sh
tree-sitter build -o ../site/grammars/rust/parser.dylib
mkdir -p ../site/grammars/rust/queries
cp queries/{highlights,injections}.scm ../site/grammars/rust/queries/
cp tree-sitter.json ../site/grammars/rust/
```

`tree-sitter.json`'s `injection-regex` lets a grammar answer to other names —
JavaScript's `^(js|javascript)$` covers ```` ```js ```` — and also resolves
languages embedded in others, like the script in an HTML block. Use the queries
from the grammar's own repo; editor collections such as nvim-treesitter's use
predicates and capture names of their own.

The parser is native code, built for one platform: one built on macOS won't
load on a Linux CI runner. Commit the queries and `tree-sitter.json`, and build
the parser wherever the site is built. A grammar that fails to load (missing
parser, ABI too old or new for wirrel's tree-sitter, bad query) is warned about
and skipped; it never fails the build. Loading a grammar runs its code, so the
directory is as trusted as wirrel itself.

Highlighted tokens are `<span class="ts-…">`, named for tree-sitter's capture
names with dots as hyphens (`function.method` is `.ts-function-method`). The
list is fixed in `highlight.rs`; a capture not on it takes its closest listed
name, or no span. The site's stylesheet colours them.

Once any grammar loads, `check` warns about fence languages none covers.

## Commands

- `wirrel index` — list articles (id, slug, title).
- `wirrel check` — validate history: subject grammar, lineage, slug
  collisions, commits doing only their own kind of work (a `create:` adds
  exactly one article and changes nothing; an `update:` adds none; a `move:`
  touches one article; a `delete:` removes one article and touches no other;
  a `meta:` changes no article; only a `delete:` removes one), dangling
  `/id/N/` links, links to deleted articles (a warning; they still resolve),
  malformed LaTeX (a warning; it renders as an error),
  missing titles (no frontmatter `title`; the slug stands in), articles
  beneath another article, and non-markdown files under the article root.
- `wirrel link <query>` — interactive fuzzy finder; prints the `/id/N/` link.
- `wirrel redirects` — print the id permalink map as JSON on stdout, for a
  separate deploy tool to consume.
- `wirrel data` — print the whole site as JSON on stdout, for a site's own
  generator to lay out. Every URL comes resolved. Top-level keys:
  - `format` — bumped when a field changes meaning or goes away.
  - `articles`, `deleted` — id order: `id`, `slug`, `path`, `title`, `url`,
    `id_url`, `changes_url`, `created`, `updated`, `deleted`, `past_slugs`,
    and for live articles `body_html`, the rendered markdown.
  - `changes` — what each commit did to each article, oldest first: `article`,
    `sha`, `commit_url`, `date`, `description`, `kind` (`create`, `update`,
    `move` with `from`/`to`, `delete` with `slug`), `added`, `deleted`.
  - `commits` — each commit that touched an article, oldest first: `sha`,
    `url`, `date`, `kind`, `description`, `body`, `articles`, and `diff`, a
    list of files (`status`, `old_path`, `new_path`, `binary`, `header`) each
    with `hunks` of `lines` (`kind` of `ctx`/`add`/`del`/`note`, `text`
    without its prefix, `old`/`new` line numbers).
  - `tree` — live articles by folder: `dir` nodes with `children`, `file`
    nodes naming their `article` id.
  - `pages` — every page the site must answer: `url`, `file` (where to write
    it), `kind`, and what it's for (`article`, `to`, `slug`, `departure`,
    `sha`).
  - `redirects` — as `wirrel redirects`.
- `wirrel verify <dir>` — check that a built site holds every page `data`
  lists; names each one missing and fails if any is.

Global flags: `--repo <path>` (default `.`), `--articles <dir>` (default
`./articles`), `--assets <dir>` (default `./assets`), `--grammars <dir>`
(default `./grammars`).

Each flag reads an environment variable when it is absent — `WIRREL_REPO`,
`WIRREL_ARTICLES`, `WIRREL_ASSETS`, `WIRREL_GRAMMARS` — so a
repo whose layout differs from the defaults can export its layout once instead
of repeating flags on every command. An explicit flag still wins over the
variable.

Every URL wirrel emits is root-relative — links and the redirect map alike. The
tool never needs to know the origin it will be served from, so the site builds
the same whatever host answers for it, and a preview deploy is a working copy
rather than one pointing at production.

## Retired slugs

A `move:` commit changes an article's slug. The old address is not redirected:
a `tombstone` page answers there saying the article has moved, and nothing more.
Deliberately — a slug can change hands, and two articles can each have passed
through the same one, so a forwarding address would have to pick a winner. The
id permalink is the handle that always resolves.

A retired slug that a live article has since reclaimed gets no tombstone; the
live page owns that address.

The changelog and an article's changes page do name the slugs a `move:` went
between, as plain text — never as links. The record is history; a slug an article
has left is not an address, and it may since have changed hands.

## Deleted articles

A `delete:` commit removes one article's file. Ids count `create:` commits, so
deletion is recorded rather than rewritten out of history — dropping a
`create:` would renumber every article after it. The deleted id is never
reassigned; re-creating the same path is a new article with a new id.

Every address the article held keeps answering:

- its last slug gets a tombstone saying an article there was deleted, unless a
  live article has since reclaimed it;
- its id permalink becomes a notice naming the article (its title read from
  the last committed version) and linking to its history, and `/id/N/`
  redirects there;
- its changes page and every commit page stay, the delete among them.

A source link to a deleted id hydrates to that notice; `check` warns about it.
Where a slug has been both moved away from and deleted at, its tombstone tells
whichever happened last.

## Layout

- `git.rs` — I/O; shells out to `git`, produces `RawCommit` data.
- `grammars.rs` — I/O; loads tree-sitter grammars from the grammars directory.
- `commits.rs` — commit-subject grammar (`create | update | move | delete | meta`).
- `routes.rs` — the address scheme; the only module holding URL literals.
- `model.rs` — pure fold of commits into articles; validation; id permalinks
  and vacated slugs.
- `frontmatter.rs` — the leading `---` metadata block (`title`).
- `markdown.rs` — pulldown-cmark rendering; hydrates `/id/N/` links to slug URLs.
- `highlight.rs` — tree-sitter highlighting of code blocks with loaded grammars.
- `diff.rs` — a commit's unified diff, parsed into files, hunks and lines.
- `view.rs` — the site as data: what `data` prints and `verify` checks.
- `html.rs` — escaping.
- `demo/` — a separate toy generator binary; runs `wirrel data` and reads
  nothing else.

Commit convention: `<type>: <description>`, type one of create, update, move,
delete, meta.
