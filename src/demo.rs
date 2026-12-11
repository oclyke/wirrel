//! A toy site, so wirrel works out of the box: every page `verify` asks for,
//! as plain HTML with no styles or scripts beyond the repo's own
//! `/assets/style.css`. It reads only the `view::Site` that `wirrel data`
//! prints, so it doubles as a worked example for a site's own generator.

use crate::diff;
use crate::html::escape;
use crate::model::Departure;
use crate::routes;
use crate::view::{ArticleView, ChangeView, PageKind, Site};
use std::collections::HashMap;

const RECENT: usize = 20;

/// Each page's file, relative to the site root, and its HTML.
pub fn pages(site: &Site) -> Vec<(String, String)> {
    let demo = Demo {
        site,
        articles: site.articles.iter().chain(&site.deleted).map(|a| (a.id, a)).collect(),
    };
    site.pages.iter().map(|p| (p.file.clone(), demo.page(&p.kind))).collect()
}

struct Demo<'a> {
    site: &'a Site,
    articles: HashMap<u32, &'a ArticleView>,
}

impl Demo<'_> {
    fn page(&self, kind: &PageKind) -> String {
        let site = self.site;
        match kind {
            PageKind::Index => {
                let mut articles: Vec<_> = site.articles.iter().collect();
                articles.sort_by_key(|a| a.title.to_lowercase());
                let list: String = articles.iter().map(|a| format!("<li>{}</li>\n", self.link(a))).collect();
                shell(
                    "index",
                    &format!(
                        "<h1>articles</h1>\n<ul>\n{list}</ul>\n<h2>recent changes</h2>\n{}",
                        self.changes(site.changes.iter().rev().take(RECENT))
                    ),
                )
            }
            PageKind::Changelog => {
                shell("changelog", &format!("<h1>changelog</h1>\n{}", self.changes(site.changes.iter().rev())))
            }
            PageKind::ArticlesById => {
                let mut all: Vec<_> = self.articles.values().collect();
                all.sort_by_key(|a| a.id);
                let list: String = all
                    .iter()
                    .map(|a| match &a.deleted {
                        Some(d) => format!("<li>{} <s>{}</s> (deleted {})</li>\n", a.id, self.link(a), date(d)),
                        None => format!("<li>{} {}</li>\n", a.id, self.link(a)),
                    })
                    .collect();
                shell("articles by id", &format!("<h1>articles by id</h1>\n<ul>\n{list}</ul>\n"))
            }
            PageKind::Article { article } => {
                let a = self.articles[article];
                shell(
                    &a.title,
                    &format!(
                        "<p><small>created {} · updated {} · <a href=\"{}\">history</a></small></p>\n{}",
                        date(&a.created),
                        date(&a.updated),
                        a.changes_url,
                        a.body_html.as_deref().unwrap_or_default()
                    ),
                )
            }
            PageKind::IdStub { article, to } => stub(&format!("id {article}"), to),
            PageKind::ArticleChanges { article } => {
                let a = self.articles[article];
                let mine = site.changes.iter().filter(|c| c.article == *article).rev();
                shell(
                    &format!("changes: {}", a.title),
                    &format!("<h1>changes: {}</h1>\n{}", self.link(a), self.changes(mine)),
                )
            }
            PageKind::DeletedArticle { article } => {
                let a = self.articles[article];
                dead_end(
                    &format!("{} has been deleted", a.title),
                    &format!(
                        "Article {} was deleted on {}. Its <a href=\"{}\">history</a> remains.",
                        a.id,
                        date(a.deleted.as_deref().unwrap_or_default()),
                        a.changes_url
                    ),
                )
            }
            PageKind::Tombstone { departure: Departure::Moved, .. } => {
                dead_end("this article has moved", "An article lived at this address and has since moved on.")
            }
            PageKind::Tombstone { departure: Departure::Deleted, .. } => {
                dead_end("this article has been deleted", "An article lived at this address and has since been deleted.")
            }
            PageKind::Commit { sha } => {
                let Some(c) = site.commits.iter().find(|c| &c.sha == sha) else {
                    return dead_end("unknown commit", "");
                };
                let touched: String = c
                    .articles
                    .iter()
                    .filter_map(|id| self.articles.get(id))
                    .map(|a| format!("<li>{}</li>\n", self.link(a)))
                    .collect();
                let body = if c.body.is_empty() { String::new() } else { format!("<p>{}</p>\n", escape(&c.body)) };
                shell(
                    &format!("{}: {}", c.kind, c.description),
                    &format!(
                        "<h1>{}: {}</h1>\n{body}<ul>\n{touched}</ul>\n<pre>{}</pre>\n",
                        c.kind,
                        escape(&c.description),
                        escape(&diff::render(&c.diff))
                    ),
                )
            }
            PageKind::NotFound => dead_end("no such article", "Nothing has been published at this address."),
        }
    }

    fn link(&self, a: &ArticleView) -> String {
        format!("<a href=\"{}\">{}</a>", a.url, escape(&a.title))
    }

    fn changes<'c>(&self, changes: impl Iterator<Item = &'c ChangeView>) -> String {
        let rows: String = changes
            .map(|c| {
                let what = self.articles.get(&c.article).map(|a| self.link(a)).unwrap_or_default();
                format!(
                    "<li>{} {} {what} <a href=\"{}\">{}</a></li>\n",
                    date(&c.date),
                    c.kind.label(),
                    c.commit_url,
                    &c.sha[..c.sha.len().min(7)]
                )
            })
            .collect();
        format!("<ul>\n{rows}</ul>\n")
    }
}

fn head(title: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<link rel=\"stylesheet\" href=\"/{}/style.css\">\n",
        escape(title),
        routes::ASSETS_DIR
    )
}

fn shell(title: &str, body: &str) -> String {
    format!(
        "{}</head>\n<body>\n<nav><a href=\"{}\">index</a> · <a href=\"{}\">changelog</a> · \
         <a href=\"{}\">by id</a></nav>\n<main>\n{body}</main>\n</body>\n</html>\n",
        head(title),
        routes::index(),
        routes::changelog(),
        routes::articles_by_id()
    )
}

/// Answers an address that has nothing to show, and keeps it out of search.
fn dead_end(title: &str, message: &str) -> String {
    let page = shell(title, &format!("<h1>{}</h1>\n<p>{message}</p>\n", escape(title)));
    page.replacen("</head>", "<meta name=\"robots\" content=\"noindex\">\n</head>", 1)
}

/// An id permalink's page: off to the article at once, and canonical there so
/// the permalink never competes with it.
fn stub(title: &str, to: &str) -> String {
    format!(
        "{}<meta http-equiv=\"refresh\" content=\"0; url={to}\">\n<link rel=\"canonical\" href=\"{to}\">\n\
         </head>\n<body>\n<p><a href=\"{to}\">{to}</a></p>\n</body>\n</html>\n",
        head(title)
    )
}

fn date(ts: &str) -> &str {
    ts.get(..10).unwrap_or(ts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{FileChange, RawCommit};
    use crate::highlight::Grammars;
    use crate::model::build_model;
    use crate::view;

    fn commit(sha: &str, subject: &str, changed: Vec<FileChange>) -> RawCommit {
        RawCommit {
            sha: sha.into(),
            subject: subject.into(),
            body: String::new(),
            date: "2026-01-01T00:00:00Z".into(),
            changed,
            stats: Vec::new(),
        }
    }

    #[test]
    fn writes_every_page_the_site_promises() {
        let commits = [
            commit("s1", "create: willow", vec![FileChange::Added("src/willow.md".into())]),
            commit("s2", "move: rename", vec![FileChange::Renamed {
                from: "src/willow.md".into(),
                to: "src/salix.md".into(),
            }]),
            commit("s3", "create: oak", vec![FileChange::Added("src/oak.md".into())]),
            commit("s4", "delete: oak", vec![FileChange::Deleted("src/oak.md".into())]),
        ];
        let model = build_model(&commits, "src");
        let sources = HashMap::from([(1, "a <b>bold</b> tree\n".to_string())]);
        let site = view::site(&model, &commits, &sources, &HashMap::new(), &Grammars::default());
        let pages: HashMap<_, _> = pages(&site).into_iter().collect();

        assert_eq!(pages.len(), site.pages.len());
        assert!(pages["article/salix/index.html"].contains("a <b>bold</b> tree"));
        assert!(pages["articles/by-id/1/index.html"].contains("url=/article/salix/"));
        assert!(pages["article/willow/index.html"].contains("noindex"));
        assert!(pages["articles/by-id/2/index.html"].contains("oak has been deleted"));
        assert!(pages["index.html"].contains("<a href=\"/article/salix/\">salix</a>"));
        assert!(pages["404.html"].contains("no such article"));
    }
}
