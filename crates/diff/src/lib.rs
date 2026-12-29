//! Text comparison: ordered equal/insert/delete runs with UTF-8 byte ranges, and
//! unified diffs. Tokenization is done here (not by `similar`) so that byte ranges,
//! line-ending handling and "no newline at end of file" are exact and documented.
//!
//! No deadline is used: `similar` is built without `std`, so it has no clock at all
//! (`std::time::Instant` panics on wasm32-unknown-unknown). Work is bounded by the
//! size/token caps, by the heuristic Myers work limit, and by the host's budgets.
use similar::{capture_diff_slices, group_diff_ops, DiffOp};
use std::borrow::Cow;
use toolkit_common::{
    check_input, ToolkitError, DIFF_MAX_BYTES, DIFF_MAX_CONTEXT, DIFF_MAX_OUTPUT, DIFF_MAX_RUNS,
    DIFF_MAX_TOKENS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Granularity {
    Line,
    Word,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Myers,
    Patience,
    Histogram,
}
impl Algorithm {
    fn similar(self) -> similar::Algorithm {
        match self {
            Self::Myers => similar::Algorithm::Myers,
            Self::Patience => similar::Algorithm::Patience,
            Self::Histogram => similar::Algorithm::Histogram,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Equal,
    Insert,
    Delete,
}

#[derive(Clone, Copy, Debug)]
pub struct CompareOptions {
    pub granularity: Granularity,
    pub algorithm: Algorithm,
    pub ignore_cr: bool,
    pub max_runs: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub kind: ChangeKind,
    pub old_start: u32,
    pub old_end: u32,
    pub new_start: u32,
    pub new_end: u32,
    pub old_token: u32,
    pub new_token: u32,
    pub tokens: u32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub equal: u32,
    pub inserted: u32,
    pub deleted: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffResult {
    pub identical: bool,
    pub old_tokens: u32,
    pub new_tokens: u32,
    pub stats: Stats,
    pub runs: Vec<Run>,
    pub truncated: bool,
}
#[derive(Clone, Debug)]
pub struct UnifiedOptions<'a> {
    pub algorithm: Algorithm,
    pub ignore_cr: bool,
    pub context: u32,
    pub old_label: &'a str,
    pub new_label: &'a str,
}

/// One side of the comparison: its tokens and their byte offsets (len = tokens + 1).
struct Side<'a> {
    tokens: Vec<&'a str>,
    offsets: Vec<usize>,
}
impl<'a> Side<'a> {
    fn new(text: &'a str, granularity: Granularity, which: &str) -> Result<Self, ToolkitError> {
        let tokens: Vec<&str> = match granularity {
            Granularity::Line => text.split_inclusive('\n').collect(),
            Granularity::Word => words(text),
        };
        if tokens.len() > DIFF_MAX_TOKENS {
            return Err(ToolkitError::limit(format!(
                "The {which} text has {} {}; maximum is {DIFF_MAX_TOKENS}",
                tokens.len(),
                if granularity == Granularity::Line {
                    "lines"
                } else {
                    "words and spaces"
                }
            )));
        }
        let mut offsets = Vec::with_capacity(tokens.len() + 1);
        let mut at = 0;
        offsets.push(0);
        for t in &tokens {
            at += t.len();
            offsets.push(at);
        }
        Ok(Self { tokens, offsets })
    }
    fn range(&self, start: usize, len: usize) -> (u32, u32) {
        (self.offsets[start] as u32, self.offsets[start + len] as u32)
    }
}

/// Maximal runs of whitespace or of non-whitespace characters.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev: Option<bool> = None;
    for (i, c) in text.char_indices() {
        let ws = c.is_whitespace();
        if prev.is_some_and(|p| p != ws) {
            out.push(&text[start..i]);
            start = i;
        }
        prev = Some(ws);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Comparison key: the token itself, or with "\r\n" folded to "\n" when ignoring CR.
fn key(token: &str, ignore_cr: bool) -> Cow<'_, str> {
    if ignore_cr && token.contains("\r\n") {
        Cow::Owned(token.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(token)
    }
}

fn check_total(old: &str, new: &str) -> Result<(), ToolkitError> {
    check_input(old.len().saturating_add(new.len()), DIFF_MAX_BYTES)
}

fn ops(old: &Side, new: &Side, algorithm: Algorithm, ignore_cr: bool) -> Vec<DiffOp> {
    let old_keys: Vec<_> = old.tokens.iter().map(|t| key(t, ignore_cr)).collect();
    let new_keys: Vec<_> = new.tokens.iter().map(|t| key(t, ignore_cr)).collect();
    capture_diff_slices(algorithm.similar(), &old_keys, &new_keys)
}

pub fn compare(old: &str, new: &str, options: CompareOptions) -> Result<DiffResult, ToolkitError> {
    check_total(old, new)?;
    if !(1..=DIFF_MAX_RUNS).contains(&options.max_runs) {
        return Err(ToolkitError::invalid(format!(
            "max-runs must be 1..{DIFF_MAX_RUNS}"
        )));
    }
    let o = Side::new(old, options.granularity, "old")?;
    let n = Side::new(new, options.granularity, "new")?;
    let mut stats = Stats::default();
    let mut runs = Vec::new();
    let mut truncated = false;
    let mut push = |run: Run, runs: &mut Vec<Run>| {
        if runs.len() < options.max_runs as usize {
            runs.push(run);
        } else {
            truncated = true;
        }
    };
    for op in ops(&o, &n, options.algorithm, options.ignore_cr) {
        // A replace is reported as a delete followed by an insert.
        let (equal, deleted, inserted) = match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => (Some((old_index, new_index, len)), None, None),
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => (None, Some((old_index, old_len, new_index)), None),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (None, None, Some((old_index, new_index, new_len))),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (
                None,
                Some((old_index, old_len, new_index)),
                Some((old_index + old_len, new_index, new_len)),
            ),
        };
        if let Some((oi, ni, len)) = equal {
            stats.equal += len as u32;
            let (os, oe) = o.range(oi, len);
            let (ns, ne) = n.range(ni, len);
            push(
                Run {
                    kind: ChangeKind::Equal,
                    old_start: os,
                    old_end: oe,
                    new_start: ns,
                    new_end: ne,
                    old_token: oi as u32,
                    new_token: ni as u32,
                    tokens: len as u32,
                },
                &mut runs,
            );
        }
        if let Some((oi, len, ni)) = deleted {
            stats.deleted += len as u32;
            let (os, oe) = o.range(oi, len);
            let (ns, _) = n.range(ni, 0);
            push(
                Run {
                    kind: ChangeKind::Delete,
                    old_start: os,
                    old_end: oe,
                    new_start: ns,
                    new_end: ns,
                    old_token: oi as u32,
                    new_token: ni as u32,
                    tokens: len as u32,
                },
                &mut runs,
            );
        }
        if let Some((oi, ni, len)) = inserted {
            stats.inserted += len as u32;
            let (os, _) = o.range(oi, 0);
            let (ns, ne) = n.range(ni, len);
            push(
                Run {
                    kind: ChangeKind::Insert,
                    old_start: os,
                    old_end: os,
                    new_start: ns,
                    new_end: ne,
                    old_token: oi as u32,
                    new_token: ni as u32,
                    tokens: len as u32,
                },
                &mut runs,
            );
        }
    }
    Ok(DiffResult {
        identical: stats.inserted == 0 && stats.deleted == 0,
        old_tokens: o.tokens.len() as u32,
        new_tokens: n.tokens.len() as u32,
        stats,
        runs,
        truncated,
    })
}

fn check_label(label: &str, which: &str) -> Result<(), ToolkitError> {
    if label.len() > 1024 {
        return Err(ToolkitError::invalid(format!(
            "The {which} label is longer than 1024 bytes"
        )));
    }
    if let Some((i, _)) = label
        .char_indices()
        .find(|&(_, c)| c.is_control() && c != '\t')
    {
        return Err(ToolkitError::invalid(format!(
            "The {which} label must not contain line breaks or control characters"
        ))
        .at(i));
    }
    Ok(())
}

/// "@@ -l,s +l,s @@" range, GNU style: a 1-line range omits ",1"; an empty range
/// starts at the line before it.
fn hunk_range(start: usize, len: usize) -> String {
    match len {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{len}", start + 1),
    }
}

pub fn unified(old: &str, new: &str, options: &UnifiedOptions) -> Result<String, ToolkitError> {
    check_total(old, new)?;
    if options.context > DIFF_MAX_CONTEXT {
        return Err(ToolkitError::invalid(format!(
            "context must be 0..{DIFF_MAX_CONTEXT}"
        )));
    }
    check_label(options.old_label, "old")?;
    check_label(options.new_label, "new")?;
    let o = Side::new(old, Granularity::Line, "old")?;
    let n = Side::new(new, Granularity::Line, "new")?;
    let groups = group_diff_ops(
        ops(&o, &n, options.algorithm, options.ignore_cr),
        options.context as usize,
    );
    let mut out = String::new();
    if groups.is_empty() {
        return Ok(out);
    }
    let emit = |out: &mut String, prefix: char, line: &str| -> Result<(), ToolkitError> {
        out.push(prefix);
        out.push_str(line);
        if !line.ends_with('\n') {
            out.push_str("\n\\ No newline at end of file\n");
        }
        if out.len() > DIFF_MAX_OUTPUT {
            return Err(ToolkitError::limit(format!(
                "Unified diff exceeds {DIFF_MAX_OUTPUT} bytes"
            )));
        }
        Ok(())
    };
    out.push_str(&format!(
        "--- {}\n+++ {}\n",
        options.old_label, options.new_label
    ));
    for group in groups {
        let (first, last) = (&group[0], &group[group.len() - 1]);
        let old_start = first.old_range().start;
        let new_start = first.new_range().start;
        let old_len = last.old_range().end - old_start;
        let new_len = last.new_range().end - new_start;
        out.push_str(&format!(
            "@@ -{} +{} @@\n",
            hunk_range(old_start, old_len),
            hunk_range(new_start, new_len)
        ));
        for op in group {
            let (or, nr) = (op.old_range(), op.new_range());
            match op {
                DiffOp::Equal { .. } => {
                    for line in &o.tokens[or] {
                        emit(&mut out, ' ', line)?;
                    }
                }
                DiffOp::Delete { .. } | DiffOp::Insert { .. } | DiffOp::Replace { .. } => {
                    for line in &o.tokens[or] {
                        emit(&mut out, '-', line)?;
                    }
                    for line in &n.tokens[nr] {
                        emit(&mut out, '+', line)?;
                    }
                }
            }
        }
    }
    Ok(out)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "diff" });
    use exports::api::{
        Algorithm, ChangeKind, CompareOptions, DiffResult, DiffRun, DiffStats, Granularity, Guest,
        ToolkitError, UnifiedOptions,
    };
    toolkit_common::wit_error!(exports::api);

    fn algorithm(a: Algorithm) -> super::Algorithm {
        match a {
            Algorithm::Myers => super::Algorithm::Myers,
            Algorithm::Patience => super::Algorithm::Patience,
            Algorithm::Histogram => super::Algorithm::Histogram,
        }
    }

    struct Component;
    impl Guest for Component {
        fn compare(
            old_text: String,
            new_text: String,
            options: CompareOptions,
        ) -> Result<DiffResult, ToolkitError> {
            let r = super::compare(
                &old_text,
                &new_text,
                super::CompareOptions {
                    granularity: match options.granularity {
                        Granularity::Line => super::Granularity::Line,
                        Granularity::Word => super::Granularity::Word,
                    },
                    algorithm: algorithm(options.algorithm),
                    ignore_cr: options.ignore_cr,
                    max_runs: options.max_runs,
                },
            )?;
            Ok(DiffResult {
                identical: r.identical,
                old_tokens: r.old_tokens,
                new_tokens: r.new_tokens,
                stats: DiffStats {
                    equal: r.stats.equal,
                    inserted: r.stats.inserted,
                    deleted: r.stats.deleted,
                },
                runs: r
                    .runs
                    .into_iter()
                    .map(|x| DiffRun {
                        kind: match x.kind {
                            super::ChangeKind::Equal => ChangeKind::Equal,
                            super::ChangeKind::Insert => ChangeKind::Insert,
                            super::ChangeKind::Delete => ChangeKind::Delete,
                        },
                        old_start: x.old_start,
                        old_end: x.old_end,
                        new_start: x.new_start,
                        new_end: x.new_end,
                        old_token: x.old_token,
                        new_token: x.new_token,
                        tokens: x.tokens,
                    })
                    .collect(),
                truncated: r.truncated,
            })
        }
        fn unified(
            old_text: String,
            new_text: String,
            options: UnifiedOptions,
        ) -> Result<String, ToolkitError> {
            Ok(super::unified(
                &old_text,
                &new_text,
                &super::UnifiedOptions {
                    algorithm: algorithm(options.algorithm),
                    ignore_cr: options.ignore_cr,
                    context: options.context,
                    old_label: &options.old_label,
                    new_label: &options.new_label,
                },
            )?)
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;
    use toolkit_common::ErrorCode;

    fn opts(granularity: Granularity) -> CompareOptions {
        CompareOptions {
            granularity,
            algorithm: Algorithm::Myers,
            ignore_cr: false,
            max_runs: 2000,
        }
    }
    fn uopts<'a>() -> UnifiedOptions<'a> {
        UnifiedOptions {
            algorithm: Algorithm::Myers,
            ignore_cr: false,
            context: 3,
            old_label: "old",
            new_label: "new",
        }
    }
    /// Rebuild both texts from the runs: proves ranges are complete, ordered and exact.
    fn rebuild(old: &str, new: &str, r: &DiffResult) -> (String, String) {
        let (mut o, mut n) = (String::new(), String::new());
        for run in &r.runs {
            let old_part = &old[run.old_start as usize..run.old_end as usize];
            let new_part = &new[run.new_start as usize..run.new_end as usize];
            match run.kind {
                ChangeKind::Equal => {
                    o.push_str(old_part);
                    n.push_str(new_part);
                }
                ChangeKind::Delete => {
                    assert!(new_part.is_empty());
                    o.push_str(old_part);
                }
                ChangeKind::Insert => {
                    assert!(old_part.is_empty());
                    n.push_str(new_part);
                }
            }
        }
        (o, n)
    }

    #[test]
    fn identical_and_empty() {
        for (a, b) in [("", ""), ("same\n", "same\n"), ("no newline", "no newline")] {
            let r = compare(a, b, opts(Granularity::Line)).unwrap();
            assert!(r.identical);
            assert_eq!(unified(a, b, &uopts()).unwrap(), "");
        }
        let r = compare("", "a\nb\n", opts(Granularity::Line)).unwrap();
        assert_eq!(
            (
                r.stats.inserted,
                r.stats.deleted,
                r.old_tokens,
                r.new_tokens
            ),
            (2, 0, 0, 2)
        );
        assert_eq!(
            unified("", "a\n", &uopts()).unwrap(),
            "--- old\n+++ new\n@@ -0,0 +1 @@\n+a\n"
        );
        assert_eq!(
            unified("a\n", "", &uopts()).unwrap(),
            "--- old\n+++ new\n@@ -1 +0,0 @@\n-a\n"
        );
    }

    #[test]
    fn insert_delete_ranges_and_rebuild() {
        let old = "alpha\nbeta\ngamma\ndelta\n";
        let new = "alpha\nBETA\ngamma\ndelta\nepsilon\n";
        let r = compare(old, new, opts(Granularity::Line)).unwrap();
        assert_eq!(
            r.stats,
            Stats {
                equal: 3,
                inserted: 2,
                deleted: 1
            }
        );
        assert_eq!(rebuild(old, new, &r), (old.into(), new.into()));
        let del = r
            .runs
            .iter()
            .find(|x| x.kind == ChangeKind::Delete)
            .unwrap();
        assert_eq!(
            (
                del.old_token,
                &old[del.old_start as usize..del.old_end as usize]
            ),
            (1, "beta\n")
        );
        assert_eq!(
            unified(old, new, &uopts()).unwrap(),
            "--- old\n+++ new\n@@ -1,4 +1,5 @@\n alpha\n-beta\n+BETA\n gamma\n delta\n+epsilon\n"
        );
    }

    #[test]
    fn missing_final_newline_and_crlf() {
        // Adding a final newline is a change, shown with the marker.
        let u = unified("a\nb", "a\nb\n", &uopts()).unwrap();
        assert_eq!(
            u,
            "--- old\n+++ new\n@@ -1,2 +1,2 @@\n a\n-b\n\\ No newline at end of file\n+b\n"
        );
        // CRLF vs LF differ by default, and are equal with ignore-cr.
        let crlf = "one\r\ntwo\r\n";
        let lf = "one\ntwo\n";
        assert!(
            !compare(crlf, lf, opts(Granularity::Line))
                .unwrap()
                .identical
        );
        let mut o = opts(Granularity::Line);
        o.ignore_cr = true;
        let r = compare(crlf, lf, o).unwrap();
        assert!(r.identical);
        // Ranges still point into each original text.
        assert_eq!((r.runs[0].old_end, r.runs[0].new_end), (10, 8));
        assert_eq!(
            unified(
                crlf,
                lf,
                &UnifiedOptions {
                    ignore_cr: true,
                    ..uopts()
                }
            )
            .unwrap(),
            ""
        );
        // ignore-cr does not hide a missing final newline.
        assert!(!compare("a\r\n", "a", o).unwrap().identical);
    }

    #[test]
    fn unicode_words_and_byte_offsets() {
        let old = "Grüße an die 世界 👩‍💻";
        let new = "Grüße an den 世界 👩‍💻!";
        let r = compare(old, new, opts(Granularity::Word)).unwrap();
        assert_eq!(rebuild(old, new, &r), (old.into(), new.into()));
        let ins: Vec<&str> = r
            .runs
            .iter()
            .filter(|x| x.kind == ChangeKind::Insert)
            .map(|x| &new[x.new_start as usize..x.new_end as usize])
            .collect();
        assert_eq!(ins, ["den", "👩‍💻!"]);
        // Every offset lies on a char boundary.
        for run in &r.runs {
            assert!(
                old.is_char_boundary(run.old_start as usize)
                    && new.is_char_boundary(run.new_end as usize)
            );
        }
        assert_eq!(words("  a\tb  "), ["  ", "a", "\t", "b", "  "]);
    }

    #[test]
    fn duplicate_lines_and_algorithms_agree_on_content() {
        let old = "x\nx\nx\ny\nx\n";
        let new = "x\ny\nx\nx\nx\n";
        for algorithm in [Algorithm::Myers, Algorithm::Patience, Algorithm::Histogram] {
            let r = compare(
                old,
                new,
                CompareOptions {
                    algorithm,
                    ..opts(Granularity::Line)
                },
            )
            .unwrap();
            assert_eq!(
                rebuild(old, new, &r),
                (old.into(), new.into()),
                "{algorithm:?}"
            );
        }
    }

    #[test]
    fn caps_truncation_and_labels() {
        let old: String = (0..100).map(|i| format!("{i}\n")).collect();
        let new: String = (0..100)
            .map(|i| {
                if i % 2 == 0 {
                    format!("{i}\n")
                } else {
                    format!("{i}x\n")
                }
            })
            .collect();
        let r = compare(
            &old,
            &new,
            CompareOptions {
                max_runs: 5,
                ..opts(Granularity::Line)
            },
        )
        .unwrap();
        assert!(r.truncated);
        assert_eq!(r.runs.len(), 5);
        assert_eq!(r.stats.deleted, 50); // stats cover everything
        assert_eq!(
            compare(
                "",
                "",
                CompareOptions {
                    max_runs: 0,
                    ..opts(Granularity::Line)
                }
            )
            .unwrap_err()
            .code,
            ErrorCode::InvalidInput
        );
        let big = "a".repeat(DIFF_MAX_BYTES / 2 + 1);
        assert_eq!(
            compare(&big, &big, opts(Granularity::Line))
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        let many = "\n".repeat(DIFF_MAX_TOKENS + 1);
        assert_eq!(
            compare(&many, "", opts(Granularity::Line))
                .unwrap_err()
                .code,
            ErrorCode::LimitExceeded
        );
        // Labels cannot inject header lines.
        let e = unified(
            "a",
            "b",
            &UnifiedOptions {
                old_label: "x\n+++ evil",
                ..uopts()
            },
        )
        .unwrap_err();
        assert_eq!((e.code, e.offset), (ErrorCode::InvalidInput, Some(1)));
        assert!(unified(
            "a",
            "b",
            &UnifiedOptions {
                old_label: "a.txt\t2026-01-01",
                ..uopts()
            }
        )
        .is_ok());
        assert!(unified(
            "a",
            "b",
            &UnifiedOptions {
                context: 101,
                ..uopts()
            }
        )
        .is_err());
    }

    #[test]
    fn context_splits_hunks() {
        let old: String = (1..=20).map(|i| format!("{i}\n")).collect();
        let new: String = (1..=20)
            .map(|i| match i {
                2 => "two\n".to_string(),
                19 => "nineteen\n".to_string(),
                _ => format!("{i}\n"),
            })
            .collect();
        let u = unified(
            &old,
            &new,
            &UnifiedOptions {
                context: 1,
                ..uopts()
            },
        )
        .unwrap();
        assert_eq!(u.matches("@@ -").count(), 2);
        assert!(u.contains("@@ -1,3 +1,3 @@\n 1\n-2\n+two\n 3\n"));
        let u0 = unified(
            &old,
            &new,
            &UnifiedOptions {
                context: 0,
                ..uopts()
            },
        )
        .unwrap();
        assert!(u0.contains("@@ -2 +2 @@\n-2\n+two\n"));
    }
}
