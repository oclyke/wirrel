//! The site as data: what a site's own generator needs to lay out its pages,
//! every URL already resolved. `wirrel data` prints it; `wirrel verify` checks
//! a built site against its `pages`.

use crate::commits::{parse_subject, Subject};
use crate::diff::{self, DiffFile};
use crate::git::RawCommit;
use crate::highlight::Grammars;
use crate::markdown;
use crate::model::{self, Article, Change, ChangeKind, Departure, Id, Model, Redirect};
use crate::routes;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Bumped when a field changes meaning or goes away; adding one doesn't.
pub const FORMAT: u32 = 1;

#[derive(Debug, Serialize)]
pub struct Site {
    pub format: u32,
    /// Live articles, id order.
    pub articles: Vec<ArticleView>,
    /// Deleted articles, id order.
    pub deleted: Vec<ArticleView>,
    /// What each commit did to each article, oldest first.
    pub changes: Vec<ChangeView>,
    /// Each commit that touched an article, oldest first.
    pub commits: Vec<CommitView>,
    /// Live articles by their place under the article root: folders first,
    /// then files, each alphabetical.
    pub tree: Vec<TreeNode>,
    /// Every page the site has promised to answer. A build that skips one
    /// fails `wirrel verify`.
    pub pages: Vec<Page>,
    pub redirects: Vec<Redirect>,
}

#[derive(Debug, Serialize)]
pub struct ArticleView {
    pub id: Id,
    pub slug: String,
    /// Repo-relative path of the source file.
    pub path: String,
    /// The frontmatter title, else the slug.
    pub title: String,
    /// Where it answers: its page, or once deleted, its id page.
    pub url: String,
    pub id_url: String,
    pub changes_url: String,
    pub created: String,
    pub updated: String,
    pub deleted: Option<String>,
    pub past_slugs: Vec<String>,
    /// The rendered markdown, id links resolved. Live articles only.
    pub body_html: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ChangeView {
    pub article: Id,
    pub sha: String,
    pub commit_url: String,
    pub date: String,
    pub description: String,
    /// `kind` plus, for a move, `from` and `to`, and for a delete, `slug`.
    #[serde(flatten)]
    pub kind: ChangeKind,
    pub added: u32,
    pub deleted: u32,
}

#[derive(Debug, Serialize)]
pub struct CommitView {
    pub sha: String,
    pub url: String,
    pub date: String,
    pub kind: &'static str,
    pub description: String,
    /// The message beneath the subject, trimmed.
    pub body: String,
    pub articles: Vec<Id>,
    pub diff: Vec<DiffFile>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TreeNode {
    Dir { name: String, children: Vec<TreeNode> },
    File { name: String, article: Id },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Page {
    pub url: String,
    /// Where the page is written, relative to the site root.
    pub file: String,
    #[serde(flatten)]
    pub kind: PageKind,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PageKind {
    Index,
    ArticlesById,
    Changelog,
    Article { article: Id },
    /// The id permalink of a live article, pointing at it, so ids resolve on a
    /// host that can't be told about redirects.
    IdStub { article: Id, to: String },
    ArticleChanges { article: Id },
    /// A deleted article's id permalink.
    DeletedArticle { article: Id },
    /// A slug an article left and nothing reclaimed.
    Tombstone { slug: String, departure: Departure },
    Commit { sha: String },
    NotFound,
}

impl Page {
    fn at(url: String, kind: PageKind) -> Page {
        Page { file: routes::file(&url), url, kind }
    }
}

/// `sources` maps live article ids to their markdown; `diffs`, shas to the
/// unified diff each commit introduced.
pub fn site(
    model: &Model,
    commits: &[RawCommit],
    sources: &HashMap<Id, String>,
    diffs: &HashMap<String, String>,
    grammars: &Grammars,
) -> Site {
    let article = |a: &Article| ArticleView {
        id: a.id,
        slug: a.slug.clone(),
        path: a.path.clone(),
        title: a.title().to_string(),
        url: a.href(),
        id_url: routes::article_by_id(a.id),
        changes_url: routes::changes_for(a.id),
        created: a.created.clone(),
        updated: a.updated.clone(),
        deleted: a.deleted.clone(),
        past_slugs: a.past_slugs.clone(),
        body_html: match a.deleted {
            Some(_) => None,
            None => sources.get(&a.id).map(|md| markdown::render(md, model, grammars)),
        },
    };
    let by_id = |list: &[Article]| {
        let mut views: Vec<_> = list.iter().map(article).collect();
        views.sort_by_key(|v| v.id);
        views
    };
    Site {
        format: FORMAT,
        articles: by_id(&model.articles),
        deleted: by_id(&model.deleted),
        changes: model.changes.iter().map(change).collect(),
        commits: with_pages(model, commits)
            .map(|(c, subject)| CommitView {
                sha: c.sha.clone(),
                url: routes::change(&c.sha),
                date: c.date.clone(),
                kind: subject.kind.label(),
                description: subject.description,
                body: c.body.trim().to_string(),
                articles: model.changes_in(&c.sha).map(|ch| ch.article).collect(),
                diff: diffs.get(&c.sha).map(|d| diff::parse(d)).unwrap_or_default(),
            })
            .collect(),
        tree: tree(model),
        pages: pages(model, commits),
        redirects: model::plan_redirects(model),
    }
}

fn change(c: &Change) -> ChangeView {
    ChangeView {
        article: c.article,
        sha: c.sha.clone(),
        commit_url: routes::change(&c.sha),
        date: c.date.clone(),
        description: c.description.clone(),
        kind: c.kind.clone(),
        added: c.added,
        deleted: c.deleted,
    }
}

/// The commits that get a page: those that touched an article.
pub fn with_pages<'a>(
    model: &'a Model,
    commits: &'a [RawCommit],
) -> impl Iterator<Item = (&'a RawCommit, Subject)> + 'a {
    commits.iter().filter_map(move |c| {
        let subject = parse_subject(&c.subject).ok()?;
        model.changes_in(&c.sha).next().map(|_| (c, subject))
    })
}

pub fn pages(model: &Model, commits: &[RawCommit]) -> Vec<Page> {
    let mut pages = vec![
        Page::at(routes::index(), PageKind::Index),
        Page::at(routes::articles_by_id(), PageKind::ArticlesById),
        Page::at(routes::changelog(), PageKind::Changelog),
    ];
    for a in &model.articles {
        let to = routes::article(&a.slug);
        pages.push(Page::at(to.clone(), PageKind::Article { article: a.id }));
        pages.push(Page::at(routes::article_by_id(a.id), PageKind::IdStub { article: a.id, to }));
        pages.push(Page::at(routes::changes_for(a.id), PageKind::ArticleChanges { article: a.id }));
    }
    for a in &model.deleted {
        pages.push(Page::at(routes::article_by_id(a.id), PageKind::DeletedArticle { article: a.id }));
        pages.push(Page::at(routes::changes_for(a.id), PageKind::ArticleChanges { article: a.id }));
    }
    for (slug, departure) in model::vacated_slugs(model) {
        pages.push(Page::at(routes::article(&slug), PageKind::Tombstone { slug, departure }));
    }
    for (c, _) in with_pages(model, commits) {
        pages.push(Page::at(routes::change(&c.sha), PageKind::Commit { sha: c.sha.clone() }));
    }
    pages.push(Page {
        url: routes::not_found(),
        file: routes::NOT_FOUND_FILE.into(),
        kind: PageKind::NotFound,
    });
    pages
}

pub fn tree(model: &Model) -> Vec<TreeNode> {
    #[derive(Default)]
    struct Dir<'a> {
        dirs: BTreeMap<&'a str, Dir<'a>>,
        files: BTreeMap<&'a str, Id>,
    }
    impl Dir<'_> {
        fn into_nodes(self) -> Vec<TreeNode> {
            let dirs = self.dirs.into_iter().map(|(name, d)| TreeNode::Dir {
                name: name.to_string(),
                children: d.into_nodes(),
            });
            let files = self
                .files
                .into_iter()
                .map(|(name, article)| TreeNode::File { name: name.to_string(), article });
            dirs.chain(files).collect()
        }
    }

    let mut root = Dir::default();
    for a in &model.articles {
        let path = a.path.strip_prefix(&model.root).unwrap_or(&a.path);
        let mut parts: Vec<&str> = path.split('/').collect();
        let Some(file) = parts.pop() else { continue };
        let dir = parts.into_iter().fold(&mut root, |d, part| d.dirs.entry(part).or_default());
        dir.files.insert(file, a.id);
    }
    root.into_nodes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::FileChange;
    use crate::model::build_model;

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

    fn history() -> Vec<RawCommit> {
        vec![
            commit("s1", "create: willow", vec![FileChange::Added("src/willow.md".into())]),
            commit("s2", "create: oak", vec![FileChange::Added("src/trees/oak.md".into())]),
            commit("s3", "move: rename", vec![FileChange::Renamed {
                from: "src/willow.md".into(),
                to: "src/salix.md".into(),
            }]),
            commit("s4", "meta: tooling", vec![FileChange::Added("build.sh".into())]),
            commit("s5", "create: alder", vec![FileChange::Added("src/alder.md".into())]),
            commit("s6", "delete: alder", vec![FileChange::Deleted("src/alder.md".into())]),
        ]
    }

    #[test]
    fn pages_cover_every_promised_address() {
        let commits = history();
        let model = build_model(&commits, "src");
        let pages = pages(&model, &commits);
        let has = |url: &str, kind: PageKind| {
            pages.iter().any(|p| p.url == url && p.kind == kind)
        };

        assert!(has("/", PageKind::Index));
        assert!(has("/article/salix/", PageKind::Article { article: 1 }));
        assert!(has("/articles/by-id/1/", PageKind::IdStub { article: 1, to: "/article/salix/".into() }));
        assert!(has("/articles/by-id/3/", PageKind::DeletedArticle { article: 3 }));
        assert!(has("/changes/by-id/3/", PageKind::ArticleChanges { article: 3 }));
        assert!(has("/article/willow/", PageKind::Tombstone { slug: "willow".into(), departure: Departure::Moved }));
        assert!(has("/article/alder/", PageKind::Tombstone { slug: "alder".into(), departure: Departure::Deleted }));
        assert!(has("/changes/by-sha/s3/", PageKind::Commit { sha: "s3".into() }));
        // A commit that touched no article gets no page.
        assert!(!pages.iter().any(|p| p.url.contains("s4")));
        assert!(pages.iter().any(|p| p.file == "404.html" && p.kind == PageKind::NotFound));
        assert!(pages.iter().any(|p| p.file == "article/trees/oak/index.html"));
    }

    #[test]
    fn site_serializes_with_resolved_urls_and_bodies() {
        let commits = history();
        let model = build_model(&commits, "src");
        let sources = HashMap::from([(2, "see [it](/id/1/)\n".to_string())]);
        let diffs = HashMap::from([("s3".to_string(), "diff --git a/x b/x\n@@ -1 +1 @@\n-a\n+b\n".to_string())]);
        let site = site(&model, &commits, &sources, &diffs, &Grammars::default());
        let json = serde_json::to_value(&site).unwrap();

        assert_eq!(json["format"], FORMAT);
        let oak = &json["articles"][1];
        assert_eq!(oak["url"], "/article/trees/oak/");
        assert!(oak["body_html"].as_str().unwrap().contains("href=\"/article/salix/\""));
        assert_eq!(json["deleted"][0]["url"], "/articles/by-id/3/");
        assert_eq!(json["deleted"][0]["body_html"], serde_json::Value::Null);

        let moved = &json["changes"][2];
        assert_eq!((&moved["kind"], &moved["from"], &moved["to"]), (&"move".into(), &"willow".into(), &"salix".into()));
        assert_eq!(moved["commit_url"], "/changes/by-sha/s3/");

        let shas: Vec<_> = site.commits.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, ["s1", "s2", "s3", "s5", "s6"]);
        assert_eq!(json["commits"][2]["diff"][0]["hunks"][0]["lines"][1]["kind"], "add");
    }

    #[test]
    fn tree_lists_folders_then_files() {
        let commits = history();
        let model = build_model(&commits, "src");
        assert_eq!(
            tree(&model),
            [
                TreeNode::Dir {
                    name: "trees".into(),
                    children: vec![TreeNode::File { name: "oak.md".into(), article: 2 }],
                },
                TreeNode::File { name: "salix.md".into(), article: 1 },
            ]
        );
    }
}
