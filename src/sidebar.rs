//! The file browser: the article tree, beside every page where there's room
//! and on the index where there isn't. Written once as a fragment that every
//! page's script fetches, so a page's weight doesn't grow with the site.

use crate::html::escape;
use crate::model::{Article, Model};
use crate::routes;
use std::collections::BTreeMap;

/// Laid out like an editor's explorer: folders first, each a `<details>`,
/// then files, named for the file rather than the title, each with an icon
/// linking its history, the one way there. Folders start open only if
/// `unfolded`; otherwise the script opens the way down to the page shown.
pub fn fragment(model: &Model, unfolded: bool) -> String {
    let mut root = Dir::default();
    for a in &model.articles {
        let path = a.path.strip_prefix(&model.root).unwrap_or(&a.path);
        root.insert(path.split('/').collect::<Vec<_>>().as_slice(), a);
    }
    let mut out = String::from("<ul class=\"tree\">\n");
    root.render(&mut out, unfolded);
    out.push_str("</ul>\n");
    out
}

fn folder(out: &mut String, name: &str, open: bool, inner: impl FnOnce(&mut String)) {
    let open = if open { " open" } else { "" };
    out.push_str(&format!(
        "<li class=\"dir\"><details{open}><summary>{}</summary><ul>\n",
        escape(name)
    ));
    inner(out);
    out.push_str("</ul></details></li>\n");
}

/// A directory being folded up from article paths. `BTreeMap` keeps each
/// level in name order.
#[derive(Default)]
struct Dir<'a> {
    entries: BTreeMap<&'a str, Entry<'a>>,
}

enum Entry<'a> {
    Dir(Dir<'a>),
    File(&'a Article),
}

impl<'a> Dir<'a> {
    fn insert(&mut self, parts: &[&'a str], a: &'a Article) {
        match parts {
            [] => {}
            [file] => {
                self.entries.insert(file, Entry::File(a));
            }
            [dir, rest @ ..] => {
                let entry = self.entries.entry(dir).or_insert_with(|| Entry::Dir(Dir::default()));
                if let Entry::Dir(d) = entry {
                    d.insert(rest, a);
                }
            }
        }
    }

    fn render(&self, out: &mut String, unfolded: bool) {
        for (name, entry) in &self.entries {
            if let Entry::Dir(d) = entry {
                folder(out, name, unfolded, |out| d.render(out, unfolded));
            }
        }
        for (name, entry) in &self.entries {
            if let Entry::File(a) = entry {
                out.push_str(&format!(
                    "<li class=\"file\"><a href=\"{}\">{name}</a>\
                     <a class=\"history\" href=\"{}\" title=\"history\" aria-label=\"history of {name}\"></a></li>\n",
                    routes::article(&a.slug),
                    routes::changes_for(a.id),
                    name = escape(name),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{FileChange, RawCommit};
    use crate::model::build_model;

    fn create(sha: &str, path: &str) -> RawCommit {
        RawCommit {
            sha: sha.into(),
            subject: format!("create: {path}"),
            body: String::new(),
            date: "2026-01-02T00:00:00Z".into(),
            changed: vec![FileChange::Added(path.into())],
            stats: Vec::new(),
        }
    }

    #[test]
    fn articles_fold_into_a_tree_with_history_icons() {
        let commits = [
            create("s1", "src/willow.md"),
            create("s2", "src/trees/oak.md"),
            create("s3", "src/alder.md"),
        ];
        let mut model = build_model(&commits, "src");
        model.articles[0].frontmatter.title = Some("The Willow".into());
        let html = fragment(&model, false);

        // Rooted at the article root, so `src/` never appears; `trees/` sorts
        // ahead of `alder.md` because folders come first.
        assert_eq!(
            html,
            "<ul class=\"tree\">\n\
             <li class=\"dir\"><details><summary>trees</summary><ul>\n\
             <li class=\"file\"><a href=\"/article/trees/oak/\">oak.md</a><a class=\"history\" href=\"/changes/by-id/2/\" title=\"history\" aria-label=\"history of oak.md\"></a></li>\n\
             </ul></details></li>\n\
             <li class=\"file\"><a href=\"/article/alder/\">alder.md</a><a class=\"history\" href=\"/changes/by-id/3/\" title=\"history\" aria-label=\"history of alder.md\"></a></li>\n\
             <li class=\"file\"><a href=\"/article/willow/\">willow.md</a><a class=\"history\" href=\"/changes/by-id/1/\" title=\"history\" aria-label=\"history of willow.md\"></a></li>\n\
             </ul>\n"
        );
        assert!(!html.contains("The Willow"));
    }
}
