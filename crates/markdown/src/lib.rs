//! Markdown analysis and rendering with pulldown-cmark (CommonMark + GFM extensions).
//!
//! Rendering is safe by construction rather than by sanitizing HTML afterwards: raw
//! HTML events are escaped (shown as text) or dropped before the HTML writer sees
//! them, and link/image destinations are checked against a scheme allow-list. The
//! writer escapes all text and attribute values. Heading attributes (`{#id .class}`)
//! are not enabled, so input cannot set ids or classes. Table column alignment is
//! dropped so the output contains no `style` attributes (CSP `style-src 'self'`).
use pulldown_cmark::{
    html, Alignment, BrokenLink, CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag,
    TagEnd,
};
use toolkit_common::{
    check_input, ToolkitError, MARKDOWN_MAX_INPUT, MARKDOWN_MAX_ITEMS, MARKDOWN_MAX_OUTPUT,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Inline,
    Reference,
    Autolink,
    Email,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    pub text: String,
    pub line: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub title: String,
    pub kind: LinkKind,
    pub image: bool,
    pub line: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeBlock {
    pub language: Option<String>,
    pub lines: u32,
    pub line: u32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndefinedReference {
    pub label: String,
    pub offset: u32,
    pub line: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub words: u32,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    pub code_blocks: Vec<CodeBlock>,
    pub undefined_references: Vec<UndefinedReference>,
    pub tasks_total: u32,
    pub tasks_done: u32,
    pub tables: u32,
    pub raw_html: u32,
    pub truncated: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawHtml {
    Escape,
    Drop,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rendered {
    pub html: String,
    pub raw_html: u32,
    pub blocked_urls: u32,
}

fn options(gfm: bool) -> Options {
    if gfm {
        Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES
    } else {
        Options::empty()
    }
}

/// 1-based line of a byte offset.
struct Lines(Vec<usize>);
impl Lines {
    fn new(s: &str) -> Self {
        Lines(
            s.bytes()
                .enumerate()
                .filter(|&(_, b)| b == b'\n')
                .map(|(i, _)| i)
                .collect(),
        )
    }
    fn of(&self, offset: usize) -> u32 {
        (self.0.partition_point(|&nl| nl < offset) + 1) as u32
    }
}

fn kind(t: LinkType) -> LinkKind {
    match t {
        LinkType::Inline => LinkKind::Inline,
        LinkType::Autolink => LinkKind::Autolink,
        LinkType::Email => LinkKind::Email,
        _ => LinkKind::Reference,
    }
}

fn push_capped<T>(list: &mut Vec<T>, item: T, truncated: &mut bool) {
    if list.len() < MARKDOWN_MAX_ITEMS {
        list.push(item);
    } else {
        *truncated = true;
    }
}

pub fn analyze(input: &str) -> Result<Info, ToolkitError> {
    check_input(input.len(), MARKDOWN_MAX_INPUT)?;
    let lines = Lines::new(input);
    let mut undefined = Vec::new();
    let mut info = Info::default();
    {
        let callback = |b: BrokenLink| {
            undefined.push((b.reference.to_string(), b.span.start));
            None
        };
        let parser = Parser::new_with_broken_link_callback(input, options(true), Some(callback));
        // Open heading: (level, text, line).
        let mut heading: Option<(u8, String, u32)> = None;
        let mut code: Option<(Option<String>, u32, u32)> = None;
        // Links are recorded at their start; text inside does not matter for the report.
        for (event, range) in parser.into_offset_iter() {
            match event {
                Event::Start(Tag::Heading { level, .. }) => {
                    heading = Some((level as u8, String::new(), lines.of(range.start)))
                }
                Event::End(TagEnd::Heading(_)) => {
                    if let Some((level, text, line)) = heading.take() {
                        push_capped(
                            &mut info.headings,
                            Heading {
                                level,
                                text: text.trim().to_string(),
                                line,
                            },
                            &mut info.truncated,
                        );
                    }
                }
                Event::Start(Tag::CodeBlock(k)) => {
                    let language = match k {
                        CodeBlockKind::Fenced(info) => {
                            info.split_whitespace().next().map(String::from)
                        }
                        CodeBlockKind::Indented => None,
                    };
                    code = Some((language, 0, lines.of(range.start)));
                }
                Event::End(TagEnd::CodeBlock) => {
                    if let Some((language, n, line)) = code.take() {
                        push_capped(
                            &mut info.code_blocks,
                            CodeBlock {
                                language,
                                lines: n,
                                line,
                            },
                            &mut info.truncated,
                        );
                    }
                }
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    ..
                }) => push_capped(
                    &mut info.links,
                    Link {
                        url: dest_url.into_string(),
                        title: title.into_string(),
                        kind: kind(link_type),
                        image: false,
                        line: lines.of(range.start),
                    },
                    &mut info.truncated,
                ),
                Event::Start(Tag::Image {
                    link_type,
                    dest_url,
                    title,
                    ..
                }) => push_capped(
                    &mut info.links,
                    Link {
                        url: dest_url.into_string(),
                        title: title.into_string(),
                        kind: kind(link_type),
                        image: true,
                        line: lines.of(range.start),
                    },
                    &mut info.truncated,
                ),
                Event::Start(Tag::Table(_)) => info.tables += 1,
                Event::TaskListMarker(done) => {
                    info.tasks_total += 1;
                    info.tasks_done += done as u32;
                }
                Event::Html(_) | Event::InlineHtml(_) => info.raw_html += 1,
                Event::Text(t) | Event::Code(t) => {
                    if let Some(c) = code.as_mut() {
                        c.1 += t.lines().count() as u32;
                    } else {
                        info.words += t.split_whitespace().count() as u32;
                    }
                    if let Some(h) = heading.as_mut() {
                        h.1.push_str(&t);
                    }
                }
                _ => {}
            }
        }
    }
    for (label, offset) in undefined {
        let line = lines.of(offset);
        push_capped(
            &mut info.undefined_references,
            UndefinedReference {
                label,
                offset: offset as u32,
                line,
            },
            &mut info.truncated,
        );
    }
    Ok(info)
}

/// Whether a destination may be rendered. Browsers strip ASCII tab/newline anywhere in a
/// URL and leading C0 controls/space, so the scheme is read after doing the same.
pub fn url_allowed(url: &str, image: bool) -> bool {
    let cleaned: String = url
        .trim_start_matches(|c: char| c <= ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let scheme_end = cleaned.find([':', '/', '?', '#']);
    let Some(end) = scheme_end.filter(|&i| cleaned[i..].starts_with(':')) else {
        return true; // relative URL, path, query or fragment
    };
    let scheme = cleaned[..end].to_ascii_lowercase();
    match scheme.as_str() {
        "http" | "https" => true,
        "mailto" => !image,
        "data" if image => {
            let rest = cleaned[end + 1..].to_ascii_lowercase();
            ["image/png", "image/gif", "image/jpeg", "image/webp"]
                .iter()
                .any(|t| {
                    rest.strip_prefix(t)
                        .is_some_and(|r| r.starts_with(';') || r.starts_with(','))
                })
        }
        _ => false,
    }
}

pub fn to_html(input: &str, raw: RawHtml, gfm: bool) -> Result<Rendered, ToolkitError> {
    check_input(input.len(), MARKDOWN_MAX_INPUT)?;
    let mut raw_html = 0u32;
    let mut blocked = 0u32;
    let events = Parser::new_ext(input, options(gfm)).filter_map(|event| match event {
        Event::Html(h) | Event::InlineHtml(h) => {
            raw_html += 1;
            match raw {
                RawHtml::Escape => Some(Event::Text(h)),
                RawHtml::Drop => None,
            }
        }
        Event::Start(Tag::Link {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = if url_allowed(&dest_url, false) {
                dest_url
            } else {
                blocked += 1;
                CowStr::Borrowed("#")
            };
            Some(Event::Start(Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            }))
        }
        Event::Start(Tag::Image {
            link_type,
            dest_url,
            title,
            id,
        }) => {
            let dest_url = if url_allowed(&dest_url, true) {
                dest_url
            } else {
                blocked += 1;
                CowStr::Borrowed("")
            };
            Some(Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }))
        }
        // Aligned cells would get style="text-align: …", which a `style-src 'self'`
        // CSP refuses; render tables without alignment so the output needs no inline style.
        Event::Start(Tag::Table(aligns)) => Some(Event::Start(Tag::Table(vec![
            Alignment::None;
            aligns.len()
        ]))),
        other => Some(other),
    });
    let mut out = String::new();
    html::push_html(&mut out, events);
    if out.len() > MARKDOWN_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "HTML output exceeds {MARKDOWN_MAX_OUTPUT} bytes"
        )));
    }
    Ok(Rendered {
        html: out,
        raw_html,
        blocked_urls: blocked,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    pub level: u8,
    pub text: String,
    pub anchor: String,
    pub line: u32,
    pub depth: u8,
    pub parent: Option<u32>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Toc {
    pub entries: Vec<TocEntry>,
    pub markdown: String,
    pub truncated: bool,
}

/// GitHub's heading anchor (github-slugger): lowercase, keep letters, marks, numbers,
/// `_`, `-` and spaces, then turn each space into `-`.
pub fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|&c| {
            c.is_alphanumeric()
                || c == '_'
                || c == '-'
                || c == ' '
                || unicode_normalization::char::is_combining_mark(c)
        })
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// Makes anchors unique the way github-slugger does: `a`, `a-1`, `a-2`, …
#[derive(Default)]
struct Slugger(std::collections::HashMap<String, u32>);
impl Slugger {
    fn unique(&mut self, base: String) -> String {
        let mut result = base.clone();
        while self.0.contains_key(&result) {
            // The counter lives on the original slug.
            let n = self.0.get_mut(&base).expect("base is registered first");
            *n += 1;
            result = format!("{base}-{n}");
        }
        self.0.insert(result.clone(), 0);
        result
    }
}

/// Backslash-escapes every ASCII punctuation character (always valid in CommonMark).
fn escape_link_text(text: &str, out: &mut String) {
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(c);
    }
}

pub fn toc(input: &str, min_level: u8, max_level: u8) -> Result<Toc, ToolkitError> {
    check_input(input.len(), MARKDOWN_MAX_INPUT)?;
    if !(1..=6).contains(&min_level) || !(1..=6).contains(&max_level) || min_level > max_level {
        return Err(ToolkitError::invalid(
            "Heading levels must be between 1 and 6, minimum not above maximum",
        ));
    }
    let lines = Lines::new(input);
    let mut toc = Toc::default();
    let mut slugger = Slugger::default();
    // Open ancestors: (level, index).
    let mut stack: Vec<(u8, u32)> = Vec::new();
    let mut heading: Option<(u8, String, u32)> = None;
    let mut in_image = 0u32;
    for (event, range) in Parser::new_ext(input, options(true)).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some((level as u8, String::new(), lines.of(range.start)))
            }
            Event::End(TagEnd::Heading(_)) => {
                let Some((level, text, line)) = heading.take() else {
                    continue;
                };
                let text = text.trim().to_string();
                // Every heading takes its anchor, even when it is out of range.
                let anchor = slugger.unique(slug(&text));
                if level < min_level || level > max_level {
                    continue;
                }
                if toc.entries.len() >= MARKDOWN_MAX_ITEMS {
                    toc.truncated = true;
                    continue;
                }
                while stack.last().is_some_and(|&(l, _)| l >= level) {
                    stack.pop();
                }
                let depth = stack.len() as u8;
                let parent = stack.last().map(|&(_, i)| i);
                stack.push((level, toc.entries.len() as u32));
                for _ in 0..depth {
                    toc.markdown.push_str("  ");
                }
                toc.markdown.push_str("- [");
                escape_link_text(&text, &mut toc.markdown);
                toc.markdown.push_str("](#");
                toc.markdown.push_str(&anchor);
                toc.markdown.push_str(")\n");
                toc.entries.push(TocEntry {
                    level,
                    text,
                    anchor,
                    line,
                    depth,
                    parent,
                });
            }
            Event::Start(Tag::Image { .. }) => in_image += 1,
            Event::End(TagEnd::Image) => in_image = in_image.saturating_sub(1),
            Event::Text(t) | Event::Code(t) if in_image == 0 => {
                if let Some(h) = heading.as_mut() {
                    h.1.push_str(&t);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(h) = heading.as_mut() {
                    h.1.push(' ');
                }
            }
            _ => {}
        }
    }
    if toc.markdown.len() > MARKDOWN_MAX_OUTPUT {
        return Err(ToolkitError::limit(format!(
            "Table of contents exceeds {MARKDOWN_MAX_OUTPUT} bytes"
        )));
    }
    Ok(toc)
}

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ world: "markdown" });
    use exports::api::{
        CodeBlock, Guest, Heading, Link, LinkKind, MarkdownInfo, RawHtmlPolicy, RenderOptions,
        RenderResult, TableOfContents, TocEntry, TocOptions, ToolkitError, UndefinedReference,
    };
    toolkit_common::wit_error!(exports::api);

    struct Component;
    impl Guest for Component {
        fn analyze(input: String) -> Result<MarkdownInfo, ToolkitError> {
            let i = super::analyze(&input)?;
            Ok(MarkdownInfo {
                words: i.words,
                headings: i
                    .headings
                    .into_iter()
                    .map(|h| Heading {
                        level: h.level,
                        text: h.text,
                        line: h.line,
                    })
                    .collect(),
                links: i
                    .links
                    .into_iter()
                    .map(|l| Link {
                        url: l.url,
                        title: l.title,
                        kind: match l.kind {
                            super::LinkKind::Inline => LinkKind::Inline,
                            super::LinkKind::Reference => LinkKind::Reference,
                            super::LinkKind::Autolink => LinkKind::Autolink,
                            super::LinkKind::Email => LinkKind::Email,
                        },
                        image: l.image,
                        line: l.line,
                    })
                    .collect(),
                code_blocks: i
                    .code_blocks
                    .into_iter()
                    .map(|c| CodeBlock {
                        language: c.language,
                        lines: c.lines,
                        line: c.line,
                    })
                    .collect(),
                undefined_references: i
                    .undefined_references
                    .into_iter()
                    .map(|u| UndefinedReference {
                        label: u.label,
                        offset: u.offset,
                        line: u.line,
                    })
                    .collect(),
                tasks_total: i.tasks_total,
                tasks_done: i.tasks_done,
                tables: i.tables,
                raw_html: i.raw_html,
                truncated: i.truncated,
            })
        }
        fn to_html(input: String, options: RenderOptions) -> Result<RenderResult, ToolkitError> {
            let raw = match options.raw_html {
                RawHtmlPolicy::Escape => super::RawHtml::Escape,
                RawHtmlPolicy::Drop => super::RawHtml::Drop,
            };
            let r = super::to_html(&input, raw, options.gfm)?;
            Ok(RenderResult {
                html: r.html,
                raw_html: r.raw_html,
                blocked_urls: r.blocked_urls,
            })
        }
        fn toc(input: String, options: TocOptions) -> Result<TableOfContents, ToolkitError> {
            let t = super::toc(&input, options.min_level, options.max_level)?;
            Ok(TableOfContents {
                entries: t
                    .entries
                    .into_iter()
                    .map(|e| TocEntry {
                        level: e.level,
                        text: e.text,
                        anchor: e.anchor,
                        line: e.line,
                        depth: e.depth,
                        parent: e.parent,
                    })
                    .collect(),
                markdown: t.markdown,
                truncated: t.truncated,
            })
        }
    }
    export!(Component);
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Grüße\n\nSome *text* with [a link](https://example.com \"T\") and [ref][docs] and [missing][nope].\n\n## Tasks\n\n- [x] done\n- [ ] todo\n\n```rust\nfn main() {}\nlet x = 1;\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n<div>raw</div>\n\n[docs]: ./docs.md\n";

    #[test]
    fn analyze_reports_structure() {
        let i = analyze(DOC).unwrap();
        assert_eq!(
            i.headings,
            [
                Heading {
                    level: 1,
                    text: "Grüße".into(),
                    line: 1
                },
                Heading {
                    level: 2,
                    text: "Tasks".into(),
                    line: 5
                }
            ]
        );
        assert_eq!(i.links.len(), 2);
        assert_eq!(
            (
                i.links[0].url.as_str(),
                i.links[0].title.as_str(),
                i.links[0].kind
            ),
            ("https://example.com", "T", LinkKind::Inline)
        );
        assert_eq!(
            (i.links[1].url.as_str(), i.links[1].kind),
            ("./docs.md", LinkKind::Reference)
        );
        assert_eq!(i.undefined_references.len(), 1);
        let u = &i.undefined_references[0];
        assert_eq!((u.label.as_str(), u.line), ("nope", 3));
        assert_eq!(
            &DOC[u.offset as usize..u.offset as usize + 15],
            "[missing][nope]"
        );
        assert_eq!(
            i.code_blocks,
            [CodeBlock {
                language: Some("rust".into()),
                lines: 2,
                line: 10
            }]
        );
        assert_eq!(
            (i.tasks_total, i.tasks_done, i.tables, i.raw_html),
            (2, 1, 1, 1)
        );
        assert!(i.words > 10);
        assert!(!i.truncated);
    }

    #[test]
    fn raw_html_is_never_emitted() {
        let input = "<script>alert(1)</script>\n\nhi <img src=x onerror=alert(1)> there\n";
        let e = to_html(input, RawHtml::Escape, true).unwrap();
        assert_eq!(e.raw_html, 2);
        assert!(
            !e.html.contains("<script") && !e.html.contains("<img"),
            "{}",
            e.html
        );
        assert!(
            e.html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
            "{}",
            e.html
        );
        let d = to_html(input, RawHtml::Drop, true).unwrap();
        assert_eq!(d.html, "<p>hi  there</p>\n");
    }

    #[test]
    fn unsafe_urls_are_blocked() {
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:x",
            " java\tscript:x",
            "vbscript:x",
            "data:text/html,<b>",
            "file:///etc/passwd",
        ] {
            assert!(!url_allowed(bad, false), "{bad:?}");
        }
        for good in [
            "https://example.com",
            "http://x",
            "mailto:a@b.c",
            "./a.md",
            "/abs",
            "#frag",
            "?q=1",
            "a/b:c",
            "docs",
        ] {
            assert!(url_allowed(good, false), "{good:?}");
        }
        assert!(url_allowed("data:image/png;base64,AAAA", true));
        assert!(!url_allowed("data:image/svg+xml,<svg>", true)); // SVG can carry script
        assert!(!url_allowed("data:image/png;base64,AAAA", false)); // not as a link
        assert!(!url_allowed("mailto:a@b.c", true));
        // Entities are decoded by the parser before the check.
        let r = to_html(
            "[x](&#106;avascript:alert(1)) ![i](javascript:x) [ok](https://e.com)\n",
            RawHtml::Escape,
            true,
        )
        .unwrap();
        assert_eq!(r.blocked_urls, 2);
        assert_eq!(r.html, "<p><a href=\"#\">x</a> <img src=\"\" alt=\"i\" /> <a href=\"https://e.com\">ok</a></p>\n");
        // Attribute values are escaped.
        let r = to_html(
            "[x](https://e.com/\"onmouseover=\"x \"t\\\"\")\n",
            RawHtml::Escape,
            true,
        )
        .unwrap();
        assert!(!r.html.contains("\"onmouseover"), "{}", r.html);
        // Heading attributes are not enabled: no ids or classes from input.
        assert_eq!(
            to_html("# H {#id .c}\n", RawHtml::Escape, true)
                .unwrap()
                .html,
            "<h1>H {#id .c}</h1>\n"
        );
    }

    #[test]
    fn gfm_toggle() {
        let t = "| a |\n|---|\n| 1 |\n\n~~s~~\n";
        assert!(to_html(t, RawHtml::Escape, true)
            .unwrap()
            .html
            .contains("<table>"));
        let plain = to_html(t, RawHtml::Escape, false).unwrap().html;
        assert!(!plain.contains("<table>") && !plain.contains("<del>"));
        let aligned = to_html("| l | r |\n|:--|--:|\n| 1 | 2 |\n", RawHtml::Escape, true)
            .unwrap()
            .html;
        assert!(
            aligned.contains("<th>l</th>") && !aligned.contains("style"),
            "{aligned}"
        );
    }

    #[test]
    fn limits_and_pathological_inputs() {
        assert!(analyze(&"a".repeat(MARKDOWN_MAX_INPUT + 1)).is_err());
        // Deep nesting and long delimiter runs stay fast (pulldown-cmark is linear-ish).
        for input in [
            ">".repeat(1_000_000),
            "*a ".repeat(500_000),
            "[".repeat(1_000_000),
            "- ".repeat(1_000_000),
            "`".repeat(1_000_000),
            "<".repeat(1_000_000),
            "[a](".repeat(500_000),
        ] {
            let t = std::time::Instant::now();
            let _ = to_html(&input, RawHtml::Escape, true);
            let _ = analyze(&input);
            let _ = toc(&input, 1, 6);
            assert!(
                t.elapsed().as_secs() < 5,
                "{:?}… took {:?}",
                &input[..8],
                t.elapsed()
            );
        }
        let many: String = (0..3000).map(|i| format!("# h{i}\n")).collect();
        let i = analyze(&many).unwrap();
        assert_eq!((i.headings.len(), i.truncated), (MARKDOWN_MAX_ITEMS, true));
    }

    #[test]
    fn toc_tree_anchors_and_markdown() {
        let doc = "# Intro\n\n## Setup `cargo`\n\n#### Deep\n\n## Setup cargo\n\nTitle *two*\n---------\n\n# Grüße & Café — ok?\n\n## ![logo](x.png) Usage\n\n```\n# not a heading\n```\n\n# Intro\n";
        let t = toc(doc, 1, 6).unwrap();
        let got: Vec<_> = t
            .entries
            .iter()
            .map(|e| {
                (
                    e.level,
                    e.text.as_str(),
                    e.anchor.as_str(),
                    e.depth,
                    e.parent,
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (1, "Intro", "intro", 0, None),
                (2, "Setup cargo", "setup-cargo", 1, Some(0)),
                (4, "Deep", "deep", 2, Some(1)),
                (2, "Setup cargo", "setup-cargo-1", 1, Some(0)),
                (2, "Title two", "title-two", 1, Some(0)),
                (1, "Grüße & Café — ok?", "grüße--café--ok", 0, None),
                (2, "Usage", "usage", 1, Some(5)),
                (1, "Intro", "intro-1", 0, None),
            ]
        );
        assert_eq!(t.entries[4].line, 9);
        assert_eq!(
            t.markdown,
            "- [Intro](#intro)\n  - [Setup cargo](#setup-cargo)\n    - [Deep](#deep)\n  - [Setup cargo](#setup-cargo-1)\n  - [Title two](#title-two)\n- [Grüße \\& Café — ok\\?](#grüße--café--ok)\n  - [Usage](#usage)\n- [Intro](#intro-1)\n"
        );
        assert!(!t.truncated);
    }

    #[test]
    fn toc_level_range_and_slugs() {
        // Out-of-range headings still reserve their anchors.
        let t = toc("# A\n## A\n### A\n## B\n", 2, 3).unwrap();
        let got: Vec<_> = t
            .entries
            .iter()
            .map(|e| (e.anchor.as_str(), e.depth, e.parent))
            .collect();
        assert_eq!(got, [("a-1", 0, None), ("a-2", 1, Some(0)), ("b", 0, None)]);
        // github-slugger: "a-1" taken by a heading, so the second "a" becomes "a-2".
        let t = toc("# a\n# a-1\n# a\n", 1, 6).unwrap();
        let anchors: Vec<_> = t.entries.iter().map(|e| e.anchor.as_str()).collect();
        assert_eq!(anchors, ["a", "a-1", "a-2"]);
        assert_eq!(slug("Cafe\u{301} [x](y) _z_"), "cafe\u{301}-xy-_z_");
        assert_eq!(slug("हिन्दी"), "हिन्दी");
        for (min, max) in [(0, 6), (1, 7), (4, 3)] {
            assert_eq!(
                toc("# a", min, max).unwrap_err().code,
                toolkit_common::ErrorCode::InvalidInput
            );
        }
        let many: String = (0..2100).map(|i| format!("# h{i}\n")).collect();
        let t = toc(&many, 1, 6).unwrap();
        assert_eq!((t.entries.len(), t.truncated), (MARKDOWN_MAX_ITEMS, true));
        assert!(toc("", 1, 6).unwrap().entries.is_empty());
    }
}
