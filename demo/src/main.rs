//! A toy site, to see wirrel work: runs `wirrel data` on a repo and writes
//! every page it lists as plain HTML, with no styles or scripts beyond the
//! repo's own `assets/style.css`. It knows wirrel only through that JSON, so
//! it doubles as a worked example for a site's own generator.

use clap::Parser;
use serde::Deserialize;
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};

/// The `format` of `wirrel data` this reads.
const FORMAT: u32 = 1;
/// Where the repo's assets land in the built site.
const ASSETS_DIR: &str = "assets";
const RECENT: usize = 20;

#[derive(Parser)]
#[command(name = "wirrel-demo", about = "Build a bare toy site from `wirrel data`")]
struct Cli {
    /// The wirrel repo to build. Must pass `wirrel check`.
    #[arg(long, env = "WIRREL_REPO", default_value = ".")]
    repo: PathBuf,

    /// Directory holding site assets, relative to the repo root; copied to
    /// `/assets/`.
    #[arg(long, env = "WIRREL_ASSETS", default_value = "./assets")]
    assets: String,

    #[arg(long, default_value = "dist")]
    out: PathBuf,

    /// The wirrel binary. Defaults to one built beside this one, else `wirrel`
    /// on the PATH.
    #[arg(long, env = "WIRREL_BIN")]
    wirrel: Option<PathBuf>,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(&cli) {
        eprintln!("error: {e}");
        process::exit(2);
    }
}

fn run(cli: &Cli) -> Result<(), Box<dyn Error>> {
    let site = load(cli)?;
    let pages = pages(&site);
    for (file, html) in &pages {
        let path = cli.out.join(file);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(path, html)?;
    }
    let assets = cli.out.join(ASSETS_DIR);
    fs::create_dir_all(&assets)?;
    copy_tree(&cli.repo.join(&cli.assets), &assets)?;
    println!("built {} pages -> {}", pages.len(), cli.out.display());
    Ok(())
}

fn load(cli: &Cli) -> Result<Site, Box<dyn Error>> {
    let wirrel = cli.wirrel.clone().unwrap_or_else(default_wirrel);
    let out = Command::new(&wirrel)
        .arg("--repo")
        .arg(&cli.repo)
        .arg("data")
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("running {}: {e}", wirrel.display()))?;
    if !out.status.success() {
        return Err(format!("`{} data` failed", wirrel.display()).into());
    }
    let site: Site = serde_json::from_slice(&out.stdout)?;
    if site.format != FORMAT {
        return Err(format!("wirrel data is format {}; this reads {FORMAT}", site.format).into());
    }
    Ok(site)
}

fn default_wirrel() -> PathBuf {
    let name = format!("wirrel{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .map(|me| me.with_file_name(&name))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| name.into())
}

fn copy_tree(src: &Path, dst: &Path) -> Result<(), Box<dyn Error>> {
    if !src.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir_all(&to)?;
            copy_tree(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

// The slice of `wirrel data` this site uses; every other field is ignored.

#[derive(Deserialize)]
struct Site {
    format: u32,
    articles: Vec<Article>,
    deleted: Vec<Article>,
    changes: Vec<Change>,
    commits: Vec<Commit>,
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Article {
    id: u32,
    title: String,
    url: String,
    changes_url: String,
    created: String,
    updated: String,
    deleted: Option<String>,
    body_html: Option<String>,
}

#[derive(Deserialize)]
struct Change {
    article: u32,
    sha: String,
    commit_url: String,
    date: String,
    kind: String,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
    kind: String,
    description: String,
    body: String,
    articles: Vec<u32>,
    diff: Vec<DiffFile>,
}

#[derive(Deserialize)]
struct DiffFile {
    header: Vec<String>,
    hunks: Vec<Hunk>,
}

#[derive(Deserialize)]
struct Hunk {
    header: String,
    lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Line {
    kind: String,
    text: String,
}

#[derive(Deserialize)]
struct Page {
    url: String,
    file: String,
    #[serde(flatten)]
    kind: PageKind,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
enum PageKind {
    Index,
    ArticlesById,
    Changelog,
    Article { article: u32 },
    IdStub { article: u32, to: String },
    ArticleChanges { article: u32 },
    DeletedArticle { article: u32 },
    Tombstone { departure: Departure },
    Commit { sha: String },
    NotFound,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Departure {
    Moved,
    Deleted,
}

/// Each page's file, relative to the site root, and its HTML.
fn pages(site: &Site) -> Vec<(String, String)> {
    let url = |want: fn(&PageKind) -> bool| {
        site.pages.iter().find(|p| want(&p.kind)).map(|p| p.url.clone()).unwrap_or_default()
    };
    let demo = Demo {
        site,
        articles: site.articles.iter().chain(&site.deleted).map(|a| (a.id, a)).collect(),
        nav: [
            ("index", url(|k| matches!(k, PageKind::Index))),
            ("changelog", url(|k| matches!(k, PageKind::Changelog))),
            ("by id", url(|k| matches!(k, PageKind::ArticlesById))),
        ],
    };
    site.pages.iter().map(|p| (p.file.clone(), demo.page(&p.kind))).collect()
}

struct Demo<'a> {
    site: &'a Site,
    articles: HashMap<u32, &'a Article>,
    nav: [(&'static str, String); 3],
}

impl Demo<'_> {
    fn page(&self, kind: &PageKind) -> String {
        let site = self.site;
        match kind {
            PageKind::Index => {
                let mut articles: Vec<_> = site.articles.iter().collect();
                articles.sort_by_key(|a| a.title.to_lowercase());
                let list: String = articles.iter().map(|a| format!("<li>{}</li>\n", self.link(a))).collect();
                self.shell(
                    "index",
                    &format!(
                        "<h1>articles</h1>\n<ul>\n{list}</ul>\n<h2>recent changes</h2>\n{}",
                        self.changes(site.changes.iter().rev().take(RECENT))
                    ),
                )
            }
            PageKind::Changelog => {
                self.shell("changelog", &format!("<h1>changelog</h1>\n{}", self.changes(site.changes.iter().rev())))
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
                self.shell("articles by id", &format!("<h1>articles by id</h1>\n<ul>\n{list}</ul>\n"))
            }
            PageKind::Article { article } => {
                let a = self.articles[article];
                self.shell(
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
                self.shell(
                    &format!("changes: {}", a.title),
                    &format!("<h1>changes: {}</h1>\n{}", self.link(a), self.changes(mine)),
                )
            }
            PageKind::DeletedArticle { article } => {
                let a = self.articles[article];
                self.dead_end(
                    &format!("{} has been deleted", a.title),
                    &format!(
                        "Article {} was deleted on {}. Its <a href=\"{}\">history</a> remains.",
                        a.id,
                        date(a.deleted.as_deref().unwrap_or_default()),
                        a.changes_url
                    ),
                )
            }
            PageKind::Tombstone { departure: Departure::Moved } => {
                self.dead_end("this article has moved", "An article lived at this address and has since moved on.")
            }
            PageKind::Tombstone { departure: Departure::Deleted } => self.dead_end(
                "this article has been deleted",
                "An article lived at this address and has since been deleted.",
            ),
            PageKind::Commit { sha } => {
                let Some(c) = site.commits.iter().find(|c| &c.sha == sha) else {
                    return self.dead_end("unknown commit", "");
                };
                let touched: String = c
                    .articles
                    .iter()
                    .filter_map(|id| self.articles.get(id))
                    .map(|a| format!("<li>{}</li>\n", self.link(a)))
                    .collect();
                let body = if c.body.is_empty() { String::new() } else { format!("<p>{}</p>\n", escape(&c.body)) };
                self.shell(
                    &format!("{}: {}", c.kind, c.description),
                    &format!(
                        "<h1>{}: {}</h1>\n{body}<ul>\n{touched}</ul>\n<pre>{}</pre>\n",
                        c.kind,
                        escape(&c.description),
                        escape(&unified(&c.diff))
                    ),
                )
            }
            PageKind::NotFound => self.dead_end("no such article", "Nothing has been published at this address."),
        }
    }

    fn link(&self, a: &Article) -> String {
        format!("<a href=\"{}\">{}</a>", a.url, escape(&a.title))
    }

    fn changes<'c>(&self, changes: impl Iterator<Item = &'c Change>) -> String {
        let rows: String = changes
            .map(|c| {
                let what = self.articles.get(&c.article).map(|a| self.link(a)).unwrap_or_default();
                format!(
                    "<li>{} {} {what} <a href=\"{}\">{}</a></li>\n",
                    date(&c.date),
                    c.kind,
                    c.commit_url,
                    &c.sha[..c.sha.len().min(7)]
                )
            })
            .collect();
        format!("<ul>\n{rows}</ul>\n")
    }

    fn shell(&self, title: &str, body: &str) -> String {
        let nav: Vec<String> = self.nav.iter().map(|(label, url)| format!("<a href=\"{url}\">{label}</a>")).collect();
        format!(
            "{}</head>\n<body>\n<nav>{}</nav>\n<main>\n{body}</main>\n</body>\n</html>\n",
            head(title),
            nav.join(" · ")
        )
    }

    /// Answers an address that has nothing to show, and keeps it out of search.
    fn dead_end(&self, title: &str, message: &str) -> String {
        let page = self.shell(title, &format!("<h1>{}</h1>\n<p>{message}</p>\n", escape(title)));
        page.replacen("</head>", "<meta name=\"robots\" content=\"noindex\">\n</head>", 1)
    }
}

fn head(title: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{}</title>\n<link rel=\"stylesheet\" href=\"/{ASSETS_DIR}/style.css\">\n",
        escape(title)
    )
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

/// The diff back as unified text.
fn unified(files: &[DiffFile]) -> String {
    let mut out = String::new();
    for f in files {
        for h in &f.header {
            out.push_str(h);
            out.push('\n');
        }
        for hunk in &f.hunks {
            out.push_str(&hunk.header);
            out.push('\n');
            for l in &hunk.lines {
                out.push(match l.kind.as_str() {
                    "add" => '+',
                    "del" => '-',
                    "note" => '\\',
                    _ => ' ',
                });
                out.push_str(&l.text);
                out.push('\n');
            }
        }
    }
    out
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn date(ts: &str) -> &str {
    ts.get(..10).unwrap_or(ts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wirrel::git::{FileChange, RawCommit};
    use wirrel::highlight::Grammars;
    use wirrel::model::build_model;
    use wirrel::view;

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

    /// Round-trips wirrel's own `view::Site` through JSON, so a change to the
    /// contract that this reader misses fails here.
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
        let diffs = HashMap::from([("s2".to_string(), "diff --git a/x b/x\n@@ -1 +1 @@\n-old\n+new\n".to_string())]);
        let wirrel_site = view::site(&model, &commits, &sources, &diffs, &Grammars::default());
        let site: Site = serde_json::from_str(&serde_json::to_string(&wirrel_site).unwrap()).unwrap();
        let pages: HashMap<_, _> = pages(&site).into_iter().collect();

        assert_eq!(pages.len(), site.pages.len());
        assert!(pages["article/salix/index.html"].contains("a <b>bold</b> tree"));
        assert!(pages["articles/by-id/1/index.html"].contains("rel=\"canonical\" href=\"/article/salix/\""));
        // Root-relative, so it resolves from an article nested at any depth.
        assert!(pages["article/salix/index.html"].contains("href=\"/assets/style.css\""));
        assert!(pages["article/willow/index.html"].contains("noindex"));
        assert!(pages["articles/by-id/2/index.html"].contains("oak has been deleted"));
        assert!(pages["index.html"].contains("<a href=\"/article/salix/\">salix</a>"));
        assert!(pages["index.html"].contains("<a href=\"/changelog/\">changelog</a>"));
        assert!(pages["404.html"].contains("no such article"));
        assert!(pages["changes/by-sha/s2/index.html"].contains("-old\n+new\n"));
    }
}
