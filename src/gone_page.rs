//! The dead ends: tombstones at slugs an article has moved away from or been
//! deleted at, a deleted article's id page, and the catch-all for addresses
//! that never held anything.

use crate::html::{date, escape};
use crate::model::Article;
use crate::routes;

/// Served at a retired slug. Deliberately silent about the destination — slug
/// history is not a forwarding address.
pub fn moved_body() -> String {
    format!(
        "<h1>this article has moved</h1>\n\
         <p>An article lived at this address and has since moved on. Where it went \
         isn't recorded here; look for it from the <a href=\"{}\">index</a>.</p>\n",
        routes::index()
    )
}

/// Served at the slug an article held when it was deleted. As silent as the
/// moved tombstone: the slug may have passed through other hands.
pub fn deleted_body() -> String {
    format!(
        "<h1>this article has been deleted</h1>\n\
         <p>An article lived at this address and has since been deleted. Try the \
         <a href=\"{}\">index</a>.</p>\n",
        routes::index()
    )
}

/// Served at a deleted article's id permalink. The id names exactly one
/// article, so unlike a slug tombstone this one can say which, and point at
/// the history that survives it.
pub fn deleted_id_body(a: &Article) -> String {
    format!(
        "<h1>{} has been deleted</h1>\n\
         <p>Article {} was deleted on {}. Its <a href=\"{}\">history</a> remains.</p>\n",
        escape(a.title()),
        a.id,
        date(a.deleted.as_deref().unwrap_or_default()),
        routes::changes_for(a.id),
    )
}

/// Served for everything else.
pub fn missing_body() -> String {
    format!(
        "<h1>no such article</h1>\n\
         <p>Nothing has been published at this address. Try the \
         <a href=\"{}\">index</a>.</p>\n",
        routes::index()
    )
}
