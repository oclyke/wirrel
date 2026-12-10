//! The front door: recent changes, then the files. Beside a sidebar, the
//! changes fill the page and scroll in place and the files are left to it;
//! without one, as on a narrow screen, the changes are cut to the latest few
//! and the files follow.

use crate::model::Model;
use crate::{changelog_page, sidebar};

pub fn body(model: &Model, recent: usize) -> String {
    format!(
        "<h2>recent changes</h2>\n<div class=\"recent\">\n{}</div>\n\
         <section class=\"files\">\n<h2>articles</h2>\n{}</section>\n",
        changelog_page::events(model, Some(recent)),
        sidebar::fragment(model, true)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{FileChange, RawCommit};
    use crate::model::build_model;

    #[test]
    fn shows_the_latest_changes_then_the_files() {
        let commits: Vec<RawCommit> = ["willow", "oak", "alder"]
            .iter()
            .enumerate()
            .map(|(i, name)| RawCommit {
                sha: format!("s{i}"),
                subject: format!("create: {name}"),
                body: String::new(),
                date: format!("2026-01-0{}T00:00:00Z", i + 1),
                changed: vec![FileChange::Added(format!("src/{name}.md"))],
                stats: Vec::new(),
            })
            .collect();
        let html = body(&build_model(&commits, "src"), 2);
        // Two sections of one page, so neither heading outranks the other.
        assert!(html.starts_with("<h2>recent changes</h2>\n<div class=\"recent\">\n<ul class=\"stream\">"), "{html}");
        assert!(html.find("alder").unwrap() < html.find("oak").unwrap(), "{html}");
        assert!(!html[..html.find("<section").unwrap()].contains("willow"), "{html}");
        assert!(html.contains("<section class=\"files\">\n<h2>articles</h2>\n<ul class=\"tree\">"), "{html}");
    }
}
