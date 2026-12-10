//! The exhaustive article listing, in id order. The tree by path is the
//! sidebar's.

use crate::html::{date, escape};
use crate::model::{Article, Model};

/// Every id ever assigned, deleted ones struck through, so the numbering has
/// no unexplained gaps.
pub fn by_id(model: &Model) -> String {
    let mut articles: Vec<&Article> = model.articles.iter().chain(&model.deleted).collect();
    articles.sort_by_key(|a| a.id);
    let mut out = String::from("<h1>articles by id</h1>\n<ul>\n");
    for a in articles {
        let (title, when) = match &a.deleted {
            Some(d) => (format!("<s>{}</s>", escape(a.title())), format!("deleted {}", date(d))),
            None => (escape(a.title()), date(&a.updated).to_string()),
        };
        out.push_str(&format!(
            "<li><code>{}</code> <a href=\"{}\">{}</a> <small>{}</small></li>\n",
            a.id,
            a.href(),
            title,
            when,
        ));
    }
    out.push_str("</ul>\n");
    out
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
    fn by_id_orders_by_id_and_shows_titles() {
        let commits = [create("s1", "src/willow.md"), create("s2", "src/oak.md")];
        let mut model = build_model(&commits, "src");
        model.articles[1].frontmatter.title = Some("Mighty Oak".into());
        let html = by_id(&model);

        assert!(html.find("willow").unwrap() < html.find("Mighty Oak").unwrap());
        assert!(html.contains("<code>1</code>"));
        assert!(html.contains("href=\"/article/oak/\""));
    }
}
