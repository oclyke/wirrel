//! End-to-end build test, driving the real binary.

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

fn wirrel(repo: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_wirrel"))
        .env_remove("WIRREL_ARTICLES")
        .env_remove("WIRREL_ASSETS")
        .env_remove("WIRREL_GRAMMARS")
        .arg("--repo")
        .arg(repo)
        .args(["--articles", "src"])
        .args(args)
        .output()
        .unwrap()
}

fn build(repo: &Path) -> PathBuf {
    let out = repo.join("dist");
    let status = wirrel(repo, &["build", "--out", out.to_str().unwrap()]).status;
    assert!(status.success());
    out
}

#[test]
fn builds_nested_articles() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::create_dir_all(repo.join("src/parent")).unwrap();
    fs::create_dir_all(repo.join("src/folder")).unwrap();

    // parent/index.md -> /article/parent/ ; folder/article.md -> /article/folder/article/
    fs::write(repo.join("src/parent/index.md"), "# parent\n").unwrap();
    commit(repo, "create: parent index");
    fs::write(repo.join("src/folder/article.md"), "# article\nsee [p](/id/1/)\n").unwrap();
    commit(repo, "create: nested article");

    let out = build(repo);
    assert!(out.join("article/parent/index.html").is_file());
    assert!(out.join("article/folder/article/index.html").is_file());
    let sidebar = fs::read_to_string(out.join("sidebar.html")).unwrap();
    assert!(sidebar.contains("<a href=\"/article/folder/article/\""), "{sidebar}");

    // /id/1/ hydrates to the parent index's route.
    let article = fs::read_to_string(out.join("article/folder/article/index.html")).unwrap();
    assert!(article.contains("href=\"/article/parent/\""));

    // The id permalink resolves without help from the host.
    let stub = fs::read_to_string(out.join("articles/by-id/1/index.html")).unwrap();
    assert!(stub.contains("url=/article/parent/"));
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
    let out = repo.join("dist");
    let refused = wirrel(repo, &["build", "--out", out.to_str().unwrap()]);
    assert!(!refused.status.success());
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("src/parent/moved.md sits beneath article src/parent/index.md"), "{stderr}");

    fs::rename(repo.join("src/parent/moved.md"), repo.join("src/moved.md")).unwrap();
    commit(repo, "move: out from under parent");
    fs::remove_file(repo.join("src/parent/doomed.md")).unwrap();
    commit(repo, "delete: doomed");

    let check = wirrel(repo, &["check"]);
    assert!(check.status.success(), "{}", String::from_utf8_lossy(&check.stderr));
    let out = build(repo);
    assert!(out.join("article/parent/index.html").is_file());
    assert!(out.join("article/moved/index.html").is_file());
}

/// The point of the scheme: an article can be named for a generated address
/// without contesting it.
#[test]
fn article_slugs_cannot_claim_a_generated_address() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/changelog.md"), "# notes on changelogs\nold\n").unwrap();
    commit(repo, "create: changelog");
    fs::write(repo.join("src/changelog.md"), "# notes on changelogs\nnew\n").unwrap();
    commit(repo, "update: revise");

    let out = build(repo);

    let generated = fs::read_to_string(out.join("changelog/index.html")).unwrap();
    assert!(generated.contains("<h1>changelog</h1>"));
    let article = fs::read_to_string(out.join("article/changelog/index.html")).unwrap();
    assert!(article.contains("notes on changelogs"));

    // Nothing but the reserved names sits at the root, so no slug can reach it.
    let mut root: Vec<String> =
        fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    root.sort();
    assert_eq!(
        root,
        ["404.html", "article", "articles", "assets", "changelog", "changes", "index.html", "sidebar.html"]
    );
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

#[test]
fn moved_article_leaves_a_tombstone() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/direction.md"), "# direction\n").unwrap();
    commit(repo, "create: direction");
    fs::rename(repo.join("src/direction.md"), repo.join("src/choosing-direction.md")).unwrap();
    commit(repo, "move: rename");

    let out = build(repo);
    assert!(out.join("article/choosing-direction/index.html").is_file());

    // The old address stays honest: it says the article moved, not where to.
    let tombstone = fs::read_to_string(out.join("article/direction/index.html")).unwrap();
    assert!(tombstone.contains("this article has moved"));
    assert!(!tombstone.contains("choosing-direction"));
    assert!(tombstone.contains("noindex"));

    let missing = fs::read_to_string(out.join("404.html")).unwrap();
    assert!(missing.contains("no such article"));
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

    let out = build(repo);
    let read = |p: &str| fs::read_to_string(out.join(p)).unwrap();

    assert!(read("article/willow/index.html").contains("this article has been deleted"));
    let notice = read("articles/by-id/1/index.html");
    assert!(notice.contains("The Willow has been deleted"));
    assert!(notice.contains("href=\"/changes/by-id/1/\""));
    assert!(read("changes/by-id/1/index.html").contains("<b>delete</b>"));
    assert!(read("article/oak/index.html").contains("href=\"/articles/by-id/1/\""));
    assert!(read("articles/by-id/index.html").contains("<s>The Willow</s>"));
}

#[test]
fn builds_change_page_with_diff() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "# willow\nold line\n").unwrap();
    commit(repo, "create: willow");
    fs::write(repo.join("src/willow.md"), "# willow\nnew line\n").unwrap();
    commit(repo, "update: change line");

    let out = build(repo);
    let pages: Vec<String> = fs::read_dir(out.join("changes/by-sha"))
        .unwrap()
        .map(|e| fs::read_to_string(e.unwrap().path().join("index.html")).unwrap())
        .collect();
    assert_eq!(pages.len(), 2, "one page each for the create and the update");

    let update = pages.iter().find(|p| p.contains("<h1>update: change line</h1>")).unwrap();
    assert!(update.contains("class=\"add\">+new line"));
    assert!(update.contains("class=\"del\">-old line"));
}

/// The article header offers a way into its own history, and every hop from
/// there resolves.
#[test]
fn article_history_lists_each_commit() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/direction.md"), "# Direction\nfirst\n").unwrap();
    commit(repo, "create: direction");
    fs::write(repo.join("src/direction.md"), "# Direction\nsecond\n").unwrap();
    commit(repo, "update: revise");
    fs::rename(repo.join("src/direction.md"), repo.join("src/choosing-direction.md")).unwrap();
    commit(repo, "move: rename");

    let out = build(repo);

    // The way to an article's history is its icon in the file tree.
    let sidebar = fs::read_to_string(out.join("sidebar.html")).unwrap();
    assert!(sidebar.contains("<a class=\"history\" href=\"/changes/by-id/1/\""), "{sidebar}");

    // All three operations are listed, each linking to its own commit page.
    let changes = fs::read_to_string(out.join("changes/by-id/1/index.html")).unwrap();
    for kind in ["<b>create</b>", "<b>update</b>", "<b>move</b>"] {
        assert!(changes.contains(kind), "missing {kind}");
    }
    assert!(changes.contains("<code>direction</code> → <code>choosing-direction</code>"));

    // A commit page exists for every one of them, creates and moves included.
    let commits: Vec<_> = fs::read_dir(out.join("changes/by-sha")).unwrap().collect();
    assert_eq!(commits.len(), 3);

    let changelog = fs::read_to_string(out.join("changelog/index.html")).unwrap();
    assert!(changelog.contains("<code>direction</code> → <code>choosing-direction</code>"));
    // The slug it left is named, never offered as a link.
    assert!(!changelog.contains("href=\"/article/direction/\""));
}

/// Every page but the index itself carries a header that leads back to it.
#[test]
fn every_page_opens_with_the_top_bar() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/direction.md"), "# Direction\n").unwrap();
    commit(repo, "create: direction");
    fs::rename(repo.join("src/direction.md"), repo.join("src/choosing-direction.md")).unwrap();
    commit(repo, "move: rename");

    let out = build(repo);
    let header = "<body>\n<header class=\"topbar\"><a href=\"/\">index</a>";

    let sha = fs::read_dir(out.join("changes/by-sha")).unwrap().next().unwrap().unwrap();
    let pages = [
        out.join("article/choosing-direction/index.html"),
        out.join("changes/by-id/1/index.html"),
        sha.path().join("index.html"),
        out.join("changelog/index.html"),
        out.join("articles/by-id/index.html"),
        out.join("article/direction/index.html"),
        out.join("404.html"),
        out.join("index.html"),
    ];
    for page in pages {
        let html = fs::read_to_string(&page).unwrap();
        assert!(html.contains(header), "no top bar on {}", page.display());
    }
}

/// The default layout: articles and assets as siblings under the repo root,
/// neither flag given.
#[test]
fn default_layout_needs_no_flags() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::create_dir_all(repo.join("articles")).unwrap();
    fs::create_dir_all(repo.join("assets")).unwrap();
    fs::write(repo.join("articles/willow.md"), "# willow\n").unwrap();
    fs::write(repo.join("assets/style.css"), "body { color: rebeccapurple }\n").unwrap();
    commit(repo, "create: willow");

    // This test is about the defaults, so the ambient env must not reach it.
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_wirrel"))
            .env_remove("WIRREL_ARTICLES")
            .env_remove("WIRREL_ASSETS")
            .env_remove("WIRREL_GRAMMARS")
            .arg("--repo")
            .arg(repo)
            .args(args)
            .output()
            .unwrap()
    };

    let out = repo.join("dist");
    assert!(run(&["build", "--out", out.to_str().unwrap()]).status.success());
    assert!(out.join("article/willow/index.html").is_file());
    assert_eq!(
        fs::read_to_string(out.join("assets/style.css")).unwrap(),
        "body { color: rebeccapurple }\n"
    );

    // Assets sit outside the article root, so they are never article candidates.
    let stderr = String::from_utf8(run(&["check"]).stderr).unwrap();
    assert!(!stderr.contains("non-markdown"), "{stderr}");
}

/// The stylesheet slot: wirrel fills it, and stands aside once the repo does.
#[test]
fn assets_are_copied_and_the_stylesheet_is_linked() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "# willow\n").unwrap();
    commit(repo, "create: willow");

    let out = build(repo);
    // Root-relative, so it resolves from an article nested at any depth. The
    // base sheet comes first so the site's own overrides it.
    let article = fs::read_to_string(out.join("article/willow/index.html")).unwrap();
    assert!(article.contains(
        "<link rel=\"stylesheet\" href=\"/assets/wirrel.css\">\n\
         <link rel=\"stylesheet\" href=\"/assets/style.css\">"
    ));
    // The rules the pages depend on ride in wirrel's own sheet; absent a
    // stylesheet of its own, the repo also gets a default `style.css`.
    assert!(fs::read_to_string(out.join("assets/wirrel.css")).unwrap().contains(".diff"));
    assert!(out.join("assets/style.css").exists());

    // Once the repo supplies assets they are copied verbatim, and win.
    fs::create_dir_all(repo.join("assets/sub")).unwrap();
    fs::write(repo.join("assets/style.css"), "body { color: rebeccapurple }\n").unwrap();
    fs::write(repo.join("assets/sub/note.txt"), "nested\n").unwrap();
    commit(repo, "meta: add assets");

    let out = build(repo);
    assert_eq!(
        fs::read_to_string(out.join("assets/style.css")).unwrap(),
        "body { color: rebeccapurple }\n"
    );
    // The base sheet is still written: the repo's sheet layers on it, never replaces it.
    assert!(fs::read_to_string(out.join("assets/wirrel.css")).unwrap().contains(".copyable"));
    assert!(out.join("assets/sub/note.txt").is_file());

    // Assets are not articles, so they draw no non-markdown complaint.
    let stderr = String::from_utf8(wirrel(repo, &["check"]).stderr).unwrap();
    assert!(!stderr.contains("non-markdown"), "{stderr}");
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

    let out = build(repo);

    let willow = fs::read_to_string(out.join("article/willow/index.html")).unwrap();
    assert!(willow.contains("<title>A Willow</title>"));
    assert!(!willow.contains("<h1>"), "title injected as a heading: {willow}");
    assert!(!willow.contains("title: A Willow"), "frontmatter leaked into the body");

    let oak = fs::read_to_string(out.join("article/oak/index.html")).unwrap();
    assert!(oak.contains("<title>oak</title>"));
    assert_eq!(oak.matches("<h1>").count(), 1, "{oak}");
}

#[test]
fn verify_accepts_a_full_build_and_names_a_missing_page() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    init(repo);
    fs::write(repo.join("src/willow.md"), "---\ntitle: Willow\n---\nbends\n").unwrap();
    commit(repo, "create: willow");
    fs::rename(repo.join("src/willow.md"), repo.join("src/salix.md")).unwrap();
    commit(repo, "move: salix");

    let data = wirrel(repo, &["data"]);
    assert!(data.status.success());
    let site: serde_json::Value = serde_json::from_slice(&data.stdout).unwrap();
    assert_eq!(site["articles"][0]["title"], "Willow");
    assert!(site["articles"][0]["body_html"].as_str().unwrap().contains("bends"));
    let moved = &site["commits"][1]["diff"][0];
    assert_eq!((&moved["status"], &moved["old_path"], &moved["new_path"]), (&"renamed".into(), &"src/willow.md".into(), &"src/salix.md".into()));
    assert!(site["pages"].as_array().unwrap().iter().any(|p| p["kind"] == "tombstone"));

    let out = build(repo);
    let verify = |out: &Path| wirrel(repo, &["verify", out.to_str().unwrap()]);
    assert!(verify(&out).status.success());

    fs::remove_file(out.join("article/willow/index.html")).unwrap();
    let failed = verify(&out);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("article/willow/index.html"));
}
