//! End-to-end tests, driving the real binary.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(repo: &Path, args: &[&str]) {
    let ok = Command::new("git").arg("-C").arg(repo).args(args).status().unwrap().success();
    assert!(ok, "git {args:?} failed");
}

fn commit(repo: &Path, msg: &str) {
    git(repo, &["add", "-A"]);
    git(repo, &["-c", "commit.gpgsign=false", "commit", "-q", "-m", msg]);
}

fn init(repo: &Path) {
    fs::create_dir_all(repo.join("src")).unwrap();
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.email", "t@t.dev"]);
    git(repo, &["config", "user.name", "t"]);
}

/// The binary with no ambient layout, so only the flags given reach it.
fn bare(repo: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_wirrel"));
    cmd.env_remove("WIRREL_ARTICLES")
        .env_remove("WIRREL_ASSETS")
        .env_remove("WIRREL_GRAMMARS")
        .arg("--repo")
        .arg(repo);
    cmd
}

fn wirrel(repo: &Path, args: &[&str]) -> std::process::Output {
    bare(repo).args(["--articles", "src"]).args(args).output().unwrap()
}

fn data(repo: &Path) -> Value {
    let out = wirrel(repo, &["data"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn demo(repo: &Path) -> PathBuf {
    let out = repo.join("dist");
    let run = wirrel(repo, &["demo", "--out", out.to_str().unwrap()]);
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    out
}

fn page<'a>(site: &'a Value, url: &str) -> &'a Value {
    site["pages"].as_array().unwrap().iter().find(|p| p["url"] == url).unwrap_or_else(|| panic!("no page at {url}"))
}

fn article<'a>(site: &'a Value, slug: &str) -> &'a Value {
    site["articles"].as_array().unwrap().iter().find(|a| a["slug"] == slug).unwrap()
}

#[test]
fn nested_articles_resolve_ids_to_their_routes() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::create_dir_all(repo.join("src/parent")).unwrap();
    fs::create_dir_all(repo.join("src/folder")).unwrap();

    fs::write(repo.join("src/parent/index.md"), "# parent\n").unwrap();
    commit(repo, "create: parent index");
    fs::write(repo.join("src/folder/article.md"), "# article\nsee [p](/id/1/)\n").unwrap();
    commit(repo, "create: nested article");

    let site = data(repo);
    assert_eq!(page(&site, "/article/parent/")["file"], "article/parent/index.html");
    assert_eq!(page(&site, "/article/folder/article/")["kind"], "article");
    assert!(article(&site, "folder/article")["body_html"].as_str().unwrap().contains("href=\"/article/parent/\""));
    assert_eq!(page(&site, "/articles/by-id/1/")["to"], "/article/parent/");
    assert_eq!(site["tree"][0]["name"], "folder");
}

/// Nesting is judged on the tree as it stands: history that once broke the
/// rule builds, provided the present doesn't.
#[test]
fn past_nesting_does_not_block_a_valid_present() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::create_dir_all(repo.join("src/parent")).unwrap();
    fs::write(repo.join("src/parent/index.md"), "# parent\n").unwrap();
    commit(repo, "create: parent");
    fs::write(repo.join("src/parent/moved.md"), "# moved\n").unwrap();
    commit(repo, "create: nested, later moved out");
    fs::write(repo.join("src/parent/doomed.md"), "# doomed\n").unwrap();
    commit(repo, "create: nested, later deleted");

    // Nested twice over now: refused, naming the article it sits beneath.
    let refused = wirrel(repo, &["data"]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("src/parent/moved.md sits beneath article src/parent/index.md"), "{stderr}");

    fs::rename(repo.join("src/parent/moved.md"), repo.join("src/moved.md")).unwrap();
    commit(repo, "move: out from under parent");
    fs::remove_file(repo.join("src/parent/doomed.md")).unwrap();
    commit(repo, "delete: doomed");

    let check = wirrel(repo, &["check"]);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let site = data(repo);
    page(&site, "/article/parent/");
    page(&site, "/article/moved/");
}

/// The point of the scheme: an article can be named for a generated address
/// without contesting it.
#[test]
fn article_slugs_cannot_claim_a_generated_address() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/changelog.md"), "# notes on changelogs\n").unwrap();
    commit(repo, "create: changelog");

    let site = data(repo);
    assert_eq!(page(&site, "/changelog/")["kind"], "changelog");
    assert_eq!(page(&site, "/article/changelog/")["kind"], "article");

    // Nothing but the reserved names sits at the root, so no slug can reach it.
    let mut root: Vec<&str> = site["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["file"].as_str().unwrap().split('/').next().unwrap())
        .collect();
    root.sort();
    root.dedup();
    assert_eq!(root, ["404.html", "article", "articles", "changelog", "changes", "index.html"]);
}

#[test]
fn redirects_command_emits_json_map() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "# willow\n").unwrap();
    commit(repo, "create: willow");

    let output = wirrel(repo, &["redirects"]);
    assert!(output.status.success());

    let json = String::from_utf8(output.stdout).unwrap();
    assert!(json.contains("\"from\": \"/articles/by-id/1/\""));
    assert!(json.contains("\"from\": \"/id/1/\""));
    assert!(json.contains("\"to\": \"/article/willow/\""));
}

/// The old address stays honest: a tombstone says the article moved, not where.
#[test]
fn moved_article_leaves_a_tombstone() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/direction.md"), "# Direction\nfirst\n").unwrap();
    commit(repo, "create: direction");
    fs::write(repo.join("src/direction.md"), "# Direction\nsecond\n").unwrap();
    commit(repo, "update: revise");
    fs::rename(repo.join("src/direction.md"), repo.join("src/choosing-direction.md")).unwrap();
    commit(repo, "move: rename");

    let site = data(repo);
    let tombstone = page(&site, "/article/direction/");
    assert_eq!((&tombstone["kind"], &tombstone["departure"]), (&"tombstone".into(), &"moved".into()));
    assert!(tombstone.get("to").is_none());

    // Every operation is recorded, the move naming both slugs, and each gets a
    // commit page: creates and moves, not just updates.
    let kinds: Vec<_> = site["changes"].as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["create", "update", "move"]);
    assert_eq!((&site["changes"][2]["from"], &site["changes"][2]["to"]), (&"direction".into(), &"choosing-direction".into()));
    assert_eq!(site["commits"].as_array().unwrap().len(), 3);
    assert_eq!(article(&site, "choosing-direction")["past_slugs"][0], "direction");
}

/// Every address a deleted article held keeps answering, and links to it land
/// on the notice rather than on nothing.
#[test]
fn deleted_article_leaves_its_addresses_answering() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "---\ntitle: The Willow\n---\nbark\n").unwrap();
    commit(repo, "create: willow");
    fs::write(repo.join("src/oak.md"), "---\ntitle: Oak\n---\nsee [w](/id/1/)\n").unwrap();
    commit(repo, "create: oak");
    fs::remove_file(repo.join("src/willow.md")).unwrap();
    commit(repo, "delete: willow");

    let site = data(repo);
    assert_eq!(page(&site, "/article/willow/")["departure"], "deleted");
    assert_eq!(page(&site, "/articles/by-id/1/")["kind"], "deleted-article");
    assert_eq!(page(&site, "/changes/by-id/1/")["kind"], "article-changes");
    let willow = &site["deleted"][0];
    assert_eq!((&willow["title"], &willow["url"]), (&"The Willow".into(), &"/articles/by-id/1/".into()));
    assert!(article(&site, "oak")["body_html"].as_str().unwrap().contains("href=\"/articles/by-id/1/\""));
}

#[test]
fn commits_carry_their_parsed_diff() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "# willow\nold line\n").unwrap();
    commit(repo, "create: willow");
    fs::write(repo.join("src/willow.md"), "# willow\nnew line\n").unwrap();
    git(repo, &["add", "-A"]);
    git(repo, &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "update: change line", "-m", "why it changed"]);
    fs::rename(repo.join("src/willow.md"), repo.join("src/salix.md")).unwrap();
    commit(repo, "move: salix");

    let site = data(repo);
    let update = &site["commits"][1];
    assert_eq!(
        (&update["kind"], &update["description"], &update["body"]),
        (&"update".into(), &"change line".into(), &"why it changed".into())
    );
    let lines = &update["diff"][0]["hunks"][0]["lines"];
    assert_eq!((&lines[1]["kind"], &lines[1]["text"]), (&"del".into(), &"old line".into()));
    assert_eq!((&lines[2]["kind"], &lines[2]["text"]), (&"add".into(), &"new line".into()));

    // Renames are detected, so a move shows only what changed.
    let moved = &site["commits"][2]["diff"][0];
    assert_eq!(
        (&moved["status"], &moved["old_path"], &moved["new_path"]),
        (&"renamed".into(), &"src/willow.md".into(), &"src/salix.md".into())
    );
}

#[test]
fn title_comes_from_frontmatter_else_the_slug() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "---\ntitle: A Willow\n---\njust prose\n").unwrap();
    commit(repo, "create: willow");
    // A level-1 heading is just content; it never becomes the title.
    fs::write(repo.join("src/oak.md"), "# Mighty Oak\nprose\n").unwrap();
    commit(repo, "create: oak");

    let site = data(repo);
    let willow = article(&site, "willow");
    assert_eq!(willow["title"], "A Willow");
    let body = willow["body_html"].as_str().unwrap();
    assert!(!body.contains("<h1>"), "title injected as a heading: {body}");
    assert!(!body.contains("title: A Willow"), "frontmatter leaked into the body");

    let oak = article(&site, "oak");
    assert_eq!(oak["title"], "oak");
    assert_eq!(oak["body_html"].as_str().unwrap().matches("<h1>").count(), 1);
}

/// The default layout: articles and assets as siblings under the repo root,
/// neither flag given.
#[test]
fn default_layout_needs_no_flags() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::create_dir_all(repo.join("articles")).unwrap();
    fs::create_dir_all(repo.join("assets/sub")).unwrap();
    fs::write(repo.join("articles/willow.md"), "# willow\n").unwrap();
    fs::write(repo.join("assets/style.css"), "body { color: rebeccapurple }\n").unwrap();
    fs::write(repo.join("assets/sub/note.txt"), "nested\n").unwrap();
    commit(repo, "create: willow");

    let out = repo.join("dist");
    let run = bare(repo).args(["demo", "--out", out.to_str().unwrap()]).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(out.join("article/willow/index.html").is_file());
    assert_eq!(fs::read_to_string(out.join("assets/style.css")).unwrap(), "body { color: rebeccapurple }\n");
    assert!(out.join("assets/sub/note.txt").is_file());

    // Assets sit outside the article root, so they are never article candidates.
    let check = bare(repo).arg("check").output().unwrap();
    let stderr = String::from_utf8(check.stderr).unwrap();
    assert!(!stderr.contains("non-markdown"), "{stderr}");
}

#[test]
fn demo_passes_verify_and_verify_names_a_missing_page() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "---\ntitle: Willow\n---\nbends\n").unwrap();
    commit(repo, "create: willow");
    fs::rename(repo.join("src/willow.md"), repo.join("src/salix.md")).unwrap();
    commit(repo, "move: salix");

    let out = demo(repo);
    let article = fs::read_to_string(out.join("article/salix/index.html")).unwrap();
    assert!(article.contains("<title>Willow</title>") && article.contains("bends"), "{article}");
    // Root-relative, so it resolves from an article nested at any depth.
    assert!(article.contains("<link rel=\"stylesheet\" href=\"/assets/style.css\">"));
    let stub = fs::read_to_string(out.join("articles/by-id/1/index.html")).unwrap();
    assert!(stub.contains("url=/article/salix/") && stub.contains("rel=\"canonical\" href=\"/article/salix/\""));

    let verify = |out: &Path| wirrel(repo, &["verify", out.to_str().unwrap()]);
    assert!(verify(&out).status.success());

    fs::remove_file(out.join("article/willow/index.html")).unwrap();
    let failed = verify(&out);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("article/willow/index.html"));
}
