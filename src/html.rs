//! Small HTML helpers shared by the rendered pages.

use crate::routes;

/// The rules the generated HTML depends on, written to the assets directory on
/// every build.
pub const BASE_STYLESHEET: &str = include_str!("base.css");

/// wirrel's default `style.css`, written to the assets directory when the repo
/// supplies none of its own.
pub const DEFAULT_STYLESHEET: &str = include_str!("default.css");

const SCRIPT: &str = concat!(include_str!("copy.js"), include_str!("sidebar.js"));

/// What every page's `<head>` carries beyond its title: at present, only an
/// optional favicon. Absolute, since the icon may live on another host.
#[derive(Debug, Default, Clone)]
pub struct Shell {
    pub favicon: Option<String>,
}

impl Shell {
    /// The head every shell shares, stylesheet links included — those links
    /// are why a page never has to know how deep it sits. The base sheet comes
    /// first so the site's own overrides it.
    fn head_common(&self) -> String {
        let icon = match &self.favicon {
            Some(url) => format!("<link rel=\"icon\" href=\"{}\">\n", escape(url)),
            None => String::new(),
        };
        format!(
            "<meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             {icon}\
             <link rel=\"stylesheet\" href=\"{}\">\n\
             <link rel=\"stylesheet\" href=\"{}\">\n",
            routes::base_stylesheet(),
            routes::stylesheet()
        )
    }

    /// Minimal HTML shell. Carries no canonical tag: every page is served at
    /// one address and links to it root-relatively, so a self-referential
    /// canonical would only restate the URL the crawler already followed. The
    /// stub pages are the exception — see `stub_page`.
    pub fn page(&self, title: &str, body: &str) -> String {
        let title = escape(title);
        format!(
            "<!doctype html>\n\
             <html lang=\"en\">\n\
             <head>\n\
             {head}\
             <title>{title}</title>\n\
             </head>\n\
             <body>\n{chrome}{body}{tail}</body>\n\
             </html>\n",
            head = self.head_common(),
            chrome = chrome(),
            tail = tail()
        )
    }

    /// Shell for a page that shouldn't be indexed and has no canonical address
    /// of its own: the dead ends.
    pub fn dead_end_page(&self, title: &str, body: &str) -> String {
        let title = escape(title);
        format!(
            "<!doctype html>\n\
             <html lang=\"en\">\n\
             <head>\n\
             {head}\
             <meta name=\"robots\" content=\"noindex\">\n\
             <title>{title}</title>\n\
             </head>\n\
             <body>\n{chrome}{body}{tail}</body>\n\
             </html>\n",
            head = self.head_common(),
            chrome = chrome(),
            tail = tail()
        )
    }

    /// A page whose only job is to name another address: canonical there, a
    /// refresh for browsers, and a visible link for everything else. Lets the
    /// id permalink resolve on a host that can't be told about redirects. This
    /// canonical points at the article rather than at itself, so the permalink
    /// never competes with the article it stands in for — the one canonical
    /// tag the site still needs.
    pub fn stub_page(&self, title: &str, target: &str) -> String {
        let title = escape(title);
        format!(
            "<!doctype html>\n\
             <html lang=\"en\">\n\
             <head>\n\
             {head}\
             <meta http-equiv=\"refresh\" content=\"0; url={target}\">\n\
             <title>{title}</title>\n\
             <link rel=\"canonical\" href=\"{target}\">\n\
             </head>\n\
             <body>\n<p><a href=\"{target}\">{target}</a></p>\n{tail}</body>\n\
             </html>\n",
            head = self.head_common(),
            tail = tail()
        )
    }
}

/// What every browsable page opens with: a bar across the top holding the
/// site-wide pages, then the sidebar, empty until the script fills it from
/// the shared fragment where the screen has room for it. The stub pages go
/// without: they're gone before anyone could browse.
fn chrome() -> String {
    format!(
        "<header class=\"topbar\"><a href=\"{}\">index</a><a href=\"{}\">changelog</a>\
         <a href=\"{}\">by id</a></header>\n\
         <nav class=\"sidebar\" aria-label=\"files\" data-src=\"{}\"></nav>\n",
        routes::index(),
        routes::changelog(),
        routes::articles_by_id(),
        routes::sidebar()
    )
}

/// The script every shell ends its body with. Last, so it never holds up
/// rendering, and inline, so it costs no extra request.
fn tail() -> String {
    format!("<script>\n{SCRIPT}</script>\n")
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The date portion of an RFC 3339 timestamp.
pub fn date(ts: &str) -> &str {
    ts.get(..10).unwrap_or(ts)
}

/// A move's endpoints, as plain text. Deliberately never linked: a slug an
/// article has left is not an address — it may have changed hands, or nothing
/// may answer there at all. The changelog records history; it doesn't offer it
/// as navigation.
pub fn slug_change(from: &str, to: &str) -> String {
    if from == to {
        return String::new();
    }
    format!(" <code>{}</code> → <code>{}</code>", slug_text(from), slug_text(to))
}

fn slug_text(slug: &str) -> String {
    if slug.is_empty() {
        "(root)".into()
    } else {
        escape(slug)
    }
}

/// An article's dates, under the top bar.
pub fn meta_header(created: &str, updated: &str) -> String {
    format!(
        "<header><small>created {} · updated {}</small></header>\n",
        date(created),
        date(updated)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shells(shell: &Shell) -> [String; 3] {
        [shell.page("t", "b"), shell.dead_end_page("t", "b"), shell.stub_page("t", "/x/")]
    }

    #[test]
    fn every_shell_links_base_then_site_stylesheet() {
        let links = "<link rel=\"stylesheet\" href=\"/assets/wirrel.css\">\n\
                     <link rel=\"stylesheet\" href=\"/assets/style.css\">";
        for html in shells(&Shell::default()) {
            assert!(html.contains(links));
        }
    }

    #[test]
    fn every_shell_ends_with_the_script() {
        for html in shells(&Shell::default()) {
            assert!(html.ends_with("</script>\n</body>\n</html>\n"), "{html}");
        }
    }

    #[test]
    fn favicon_is_linked_only_when_given() {
        for html in shells(&Shell::default()) {
            assert!(!html.contains("rel=\"icon\""));
        }
        let shell = Shell { favicon: Some("https://cdn.example/a&b.png".into()) };
        for html in shells(&shell) {
            assert!(html.contains("<link rel=\"icon\" href=\"https://cdn.example/a&amp;b.png\">"));
        }
    }

    #[test]
    fn browsable_shells_open_with_the_top_bar_and_sidebar_and_the_stub_does_not() {
        let [page, dead_end, stub] = shells(&Shell::default());
        let chrome = "<body>\n<header class=\"topbar\"><a href=\"/\">index</a>\
                      <a href=\"/changelog/\">changelog</a><a href=\"/articles/by-id/\">by id</a></header>\n\
                      <nav class=\"sidebar\" aria-label=\"files\" data-src=\"/sidebar.html\"></nav>\n";
        assert!(page.contains(chrome), "{page}");
        assert!(dead_end.contains(chrome), "{dead_end}");
        assert!(!stub.contains("<header") && !stub.contains("<nav"), "{stub}");
    }

    #[test]
    fn stub_points_at_its_target() {
        let html = Shell::default().stub_page("id 3", "/article/willow/");
        assert!(html.contains("url=/article/willow/"));
        assert!(html.contains("rel=\"canonical\" href=\"/article/willow/\""));
        assert!(html.contains("<a href=\"/article/willow/\">"));
    }

    #[test]
    fn article_header_shows_dates() {
        let h = meta_header("2026-01-02T00:00:00Z", "2026-03-04T12:00:00Z");
        assert_eq!(h, "<header><small>created 2026-01-02 · updated 2026-03-04</small></header>\n");
    }
}
