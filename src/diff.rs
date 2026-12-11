//! A commit's unified diff, parsed into files, hunks, and lines, so a site can
//! lay it out however it likes. Lossless: `render` gives back the input.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiffFile {
    pub status: FileStatus,
    /// `None` for an added file.
    pub old_path: Option<String>,
    /// `None` for a deleted file.
    pub new_path: Option<String>,
    pub binary: bool,
    /// Every line before the first hunk, verbatim: `diff --git`, `index`,
    /// mode lines, `---`/`+++`.
    pub header: Vec<String>,
    pub hunks: Vec<Hunk>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileStatus {
    Added,
    Deleted,
    Modified,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hunk {
    /// The `@@ … @@` line, verbatim.
    pub header: String,
    pub old_start: u32,
    pub new_start: u32,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Line {
    pub kind: LineKind,
    /// The line without its one-character prefix.
    pub text: String,
    pub old: Option<u32>,
    pub new: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LineKind {
    Ctx,
    Add,
    Del,
    /// `\ No newline at end of file`.
    Note,
}

impl LineKind {
    fn prefix(self) -> char {
        match self {
            LineKind::Ctx => ' ',
            LineKind::Add => '+',
            LineKind::Del => '-',
            LineKind::Note => '\\',
        }
    }
}

pub fn parse(diff: &str) -> Vec<DiffFile> {
    let mut files: Vec<DiffFile> = Vec::new();
    let mut counters = (0, 0);
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            files.push(DiffFile {
                status: FileStatus::Modified,
                old_path: None,
                new_path: None,
                binary: false,
                header: vec![line.to_string()],
                hunks: Vec::new(),
            });
            continue;
        }
        let Some(file) = files.last_mut() else { continue };
        if line.starts_with("@@") {
            let (old_start, new_start) = hunk_starts(line);
            counters = (old_start, new_start);
            file.hunks.push(Hunk { header: line.to_string(), old_start, new_start, lines: Vec::new() });
        } else if let Some(hunk) = file.hunks.last_mut() {
            hunk.lines.push(hunk_line(line, &mut counters));
        } else {
            file.header.push(line.to_string());
        }
    }
    for f in &mut files {
        resolve_header(f);
    }
    files
}

/// The diff text back, line for line.
pub fn render(files: &[DiffFile]) -> String {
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
                out.push(l.kind.prefix());
                out.push_str(&l.text);
                out.push('\n');
            }
        }
    }
    out
}

fn hunk_line(line: &str, (old, new): &mut (u32, u32)) -> Line {
    let mut chars = line.chars();
    let kind = match chars.next() {
        Some('+') => LineKind::Add,
        Some('-') => LineKind::Del,
        Some('\\') => LineKind::Note,
        // An empty line is a context line whose trailing space was lost.
        _ => LineKind::Ctx,
    };
    let text = if line.is_empty() { "" } else { chars.as_str() }.to_string();
    let (o, n) = match kind {
        LineKind::Ctx => (Some(*old), Some(*new)),
        LineKind::Add => (None, Some(*new)),
        LineKind::Del => (Some(*old), None),
        LineKind::Note => (None, None),
    };
    *old += o.is_some() as u32;
    *new += n.is_some() as u32;
    Line { kind, text, old: o, new: n }
}

/// `@@ -a[,b] +c[,d] @@` → `(a, c)`.
fn hunk_starts(header: &str) -> (u32, u32) {
    let mut parts = header.split_whitespace().skip(1);
    let start = |part: Option<&str>, sign: char| {
        part.and_then(|p| p.strip_prefix(sign))
            .and_then(|p| p.split(',').next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    let old = start(parts.next(), '-');
    let new = start(parts.next(), '+');
    (old, new)
}

fn resolve_header(f: &mut DiffFile) {
    let (mut old, mut new) = (None, None);
    let mut rename = (None, None);
    for h in &f.header[1..] {
        if h.starts_with("new file mode") {
            f.status = FileStatus::Added;
        } else if h.starts_with("deleted file mode") {
            f.status = FileStatus::Deleted;
        } else if let Some(p) = h.strip_prefix("rename from ") {
            f.status = FileStatus::Renamed;
            rename.0 = Some(unquote(p));
        } else if let Some(p) = h.strip_prefix("rename to ") {
            rename.1 = Some(unquote(p));
        } else if h.starts_with("Binary files ") || h == "GIT binary patch" {
            f.binary = true;
        } else if let Some(p) = h.strip_prefix("--- ") {
            old = Some(side(p, "a/"));
        } else if let Some(p) = h.strip_prefix("+++ ") {
            new = Some(side(p, "b/"));
        }
    }
    // Without `---`/`+++` (a pure rename, a mode change, a binary file) the
    // paths come from the rename lines, else from `diff --git a/P b/P`.
    let (old, new) = match (old, new, rename) {
        (Some(o), Some(n), _) => (o, n),
        (_, _, (Some(o), Some(n))) => (Some(o), Some(n)),
        _ => {
            let p = same_path(&f.header[0]);
            (p.clone(), p)
        }
    };
    f.old_path = if f.status == FileStatus::Added { None } else { old };
    f.new_path = if f.status == FileStatus::Deleted { None } else { new };
}

/// One side of a `---`/`+++` line: `None` for `/dev/null`. Git appends a tab
/// to a path holding a space.
fn side(p: &str, prefix: &str) -> Option<String> {
    let p = p.strip_suffix('\t').unwrap_or(p);
    if p == "/dev/null" {
        return None;
    }
    let p = unquote(p);
    Some(p.strip_prefix(prefix).map(str::to_string).unwrap_or(p))
}

/// `diff --git a/P b/P`, when both sides name the same unquoted path.
fn same_path(line: &str) -> Option<String> {
    let rest = line.strip_prefix("diff --git a/")?;
    let n = rest.len().checked_sub(3)? / 2;
    let (p, tail) = (rest.get(..n)?, rest.get(n..)?);
    (tail.strip_prefix(" b/")? == p).then(|| p.to_string())
}

/// Git's C-style quoting, applied to paths with unusual bytes.
fn unquote(p: &str) -> String {
    let Some(inner) = p.strip_prefix('"').and_then(|p| p.strip_suffix('"')) else {
        return p.to_string();
    };
    let mut bytes = Vec::new();
    let mut it = inner.bytes().peekable();
    while let Some(b) = it.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match it.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(d @ b'0'..=b'7') => {
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    match it.peek() {
                        Some(&d @ b'0'..=b'7') => {
                            v = v * 8 + (d - b'0') as u32;
                            it.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(v as u8);
            }
            Some(other) => bytes.push(other),
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "\
diff --git a/src/willow.md b/src/willow.md
index 1111111..2222222 100644
--- a/src/willow.md
+++ b/src/willow.md
@@ -1,3 +1,3 @@ heading
 keep
-old
+new
 --- a rule, not a header
@@ -10 +10,2 @@
 tail
+more
\\ No newline at end of file
diff --git a/src/oak.md b/src/oak.md
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/src/oak.md
@@ -0,0 +1 @@
+acorn
diff --git a/old name.md b/new name.md
similarity index 100%
rename from old name.md
rename to new name.md
diff --git \"a/caf\\303\\251.md\" \"b/caf\\303\\251.md\"
deleted file mode 100644
index 4444444..0000000
--- \"a/caf\\303\\251.md\"
+++ /dev/null
@@ -1 +0,0 @@
-gone
";

    #[test]
    fn parses_files_hunks_and_line_numbers() {
        let files = parse(DIFF);
        assert_eq!(files.len(), 4);

        let willow = &files[0];
        assert_eq!(willow.status, FileStatus::Modified);
        assert_eq!(willow.new_path.as_deref(), Some("src/willow.md"));
        assert_eq!(willow.hunks.len(), 2);
        let lines = &willow.hunks[0].lines;
        assert_eq!((lines[1].kind, lines[1].old, lines[1].new), (LineKind::Del, Some(2), None));
        assert_eq!((lines[2].kind, lines[2].old, lines[2].new), (LineKind::Add, None, Some(2)));
        // A context line that looks like a file header stays in the hunk.
        assert_eq!((lines[3].kind, lines[3].text.as_str()), (LineKind::Ctx, "--- a rule, not a header"));
        assert_eq!(willow.hunks[1].lines[2].kind, LineKind::Note);

        assert_eq!(files[1].status, FileStatus::Added);
        assert_eq!((files[1].old_path.as_deref(), files[1].new_path.as_deref()), (None, Some("src/oak.md")));

        assert_eq!(files[2].status, FileStatus::Renamed);
        assert_eq!(files[2].old_path.as_deref(), Some("old name.md"));
        assert_eq!(files[2].new_path.as_deref(), Some("new name.md"));
        assert!(files[2].hunks.is_empty());

        assert_eq!(files[3].status, FileStatus::Deleted);
        assert_eq!((files[3].old_path.as_deref(), files[3].new_path.as_deref()), (Some("café.md"), None));
    }

    #[test]
    fn renders_back_to_the_input() {
        assert_eq!(render(&parse(DIFF)), DIFF);
    }

    #[test]
    fn path_comes_from_the_git_line_without_other_clues() {
        let files = parse("diff --git a/a b c.bin b/a b c.bin\nindex 1..2 100644\nBinary files a/a b c.bin and b/a b c.bin differ\n");
        assert!(files[0].binary);
        assert_eq!(files[0].old_path.as_deref(), Some("a b c.bin"));
    }
}
