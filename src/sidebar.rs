//! The file browser: the article tree, beside every page where there's room
//! and on the index where there isn't. Written once as a fragment that every
//! page's script fetches, so a page's weight doesn't grow with the site.

use crate::html::escape;
use crate::model::Model;
use crate::routes;
use crate::view::{tree, TreeNode};

pub fn fragment(model: &Model, unfolded: bool) -> String {
    let mut out = String::from("<ul class=\"tree\">\n");
    render(model, &tree(model), &mut out, unfolded);
    out.push_str("</ul>\n");
    out
}

fn render(model: &Model, nodes: &[TreeNode], out: &mut String, unfolded: bool) {
    for node in nodes {
        match node {
            TreeNode::Dir { name, children } => {
                let open = if unfolded { " open" } else { "" };
                out.push_str(&format!(
                    "<li class=\"dir\"><details{open}><summary>{}</summary><ul>\n",
                    escape(name)
                ));
                render(model, children, out, unfolded);
                out.push_str("</ul></details></li>\n");
            }
            TreeNode::File { name, article } => {
                let Some(a) = model.by_id(*article) else { continue };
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
