use super::prelude::*;
use toolkit_common::MARKDOWN_MAX_INPUT;

pub const VERSION: &str = "0.2.0";
mod bind {
    wasmtime::component::bindgen!({ path: "../../crates/markdown/wit", world: "markdown" });
}
use bind::exports::api;

#[derive(Clone, Copy, ValueEnum)]
pub enum RawHtml {
    /// Show raw HTML as text.
    Escape,
    /// Remove raw HTML.
    Drop,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// Headings, links, code blocks, tasks and undefined references as JSON.
    Analyze { input: PathBuf },
    /// Render to an HTML fragment (raw HTML escaped or dropped, unsafe URLs blocked).
    Html {
        input: PathBuf,
        #[arg(long, value_enum, default_value = "escape")]
        raw_html: RawHtml,
        /// Plain CommonMark: no tables, strikethrough, task lists or footnotes.
        #[arg(long)]
        no_gfm: bool,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
    /// Table of contents from the headings: a nested Markdown list of links, or JSON.
    Toc {
        input: PathBuf,
        /// Shallowest heading level to include.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=6))]
        min_level: u8,
        /// Deepest heading level to include.
        #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u8).range(1..=6))]
        max_level: u8,
        /// Print the entries (level, text, anchor, line, depth, parent) as JSON.
        #[arg(long)]
        json: bool,
        #[arg(short, long, default_value = "-")]
        output: PathBuf,
    },
}

fn kind(k: api::LinkKind) -> &'static str {
    match k {
        api::LinkKind::Inline => "inline",
        api::LinkKind::Reference => "reference",
        api::LinkKind::Autolink => "autolink",
        api::LinkKind::Email => "email",
    }
}

pub fn run(root: &Path, cmd: Cmd) -> Result<Exit> {
    let (c, l, mut s) = load(root, "markdown", VERSION)?;
    let b = bind::Markdown::instantiate(&mut s, &c, &l).map_err(packaging)?;
    match cmd {
        Cmd::Analyze { input } => {
            let text = read_text(&input, MARKDOWN_MAX_INPUT)?;
            let i = b
                .api()
                .call_analyze(&mut s, &text)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            print_json(json!({
                "words": i.words,
                "headings": i.headings.iter().map(|h| json!({"level": h.level, "text": h.text, "line": h.line})).collect::<Vec<_>>(),
                "links": i.links.iter().map(|k| json!({"url": k.url, "title": k.title, "kind": kind(k.kind), "image": k.image, "line": k.line})).collect::<Vec<_>>(),
                "codeBlocks": i.code_blocks.iter().map(|c| json!({"language": c.language, "lines": c.lines, "line": c.line})).collect::<Vec<_>>(),
                "undefinedReferences": i.undefined_references.iter().map(|u| json!({"label": u.label, "offset": u.offset, "line": u.line})).collect::<Vec<_>>(),
                "tasksTotal": i.tasks_total, "tasksDone": i.tasks_done, "tables": i.tables, "rawHtml": i.raw_html, "truncated": i.truncated,
            }))?;
        }
        Cmd::Html {
            input,
            raw_html,
            no_gfm,
            output,
        } => {
            let text = read_text(&input, MARKDOWN_MAX_INPUT)?;
            let options = api::RenderOptions {
                raw_html: match raw_html {
                    RawHtml::Escape => api::RawHtmlPolicy::Escape,
                    RawHtml::Drop => api::RawHtmlPolicy::Drop,
                },
                gfm: !no_gfm,
            };
            let r = b
                .api()
                .call_to_html(&mut s, &text, options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            if r.raw_html > 0 || r.blocked_urls > 0 {
                eprintln!(
                    "toolkit: {} raw HTML piece(s) {}, {} unsafe URL(s) blocked",
                    r.raw_html,
                    if matches!(raw_html, RawHtml::Escape) {
                        "escaped"
                    } else {
                        "dropped"
                    },
                    r.blocked_urls
                );
            }
            write_output(&output, r.html.as_bytes())?;
        }
        Cmd::Toc {
            input,
            min_level,
            max_level,
            json,
            output,
        } => {
            let text = read_text(&input, MARKDOWN_MAX_INPUT)?;
            let options = api::TocOptions {
                min_level,
                max_level,
            };
            let t = b
                .api()
                .call_toc(&mut s, &text, options)
                .map_err(trap)?
                .map_err(|e| crate::guest_err!(api, e))?;
            if t.truncated {
                eprintln!("toolkit: more than 2000 headings; the rest are left out");
            }
            if json {
                let value = json!({
                    "entries": t.entries.iter().map(|e| json!({"level": e.level, "text": e.text, "anchor": e.anchor, "line": e.line, "depth": e.depth, "parent": e.parent})).collect::<Vec<_>>(),
                    "truncated": t.truncated,
                });
                let mut bytes = serde_json::to_vec_pretty(&value)?;
                bytes.push(b'\n');
                write_output(&output, &bytes)?;
            } else {
                write_output(&output, t.markdown.as_bytes())?;
            }
        }
    }
    Ok(Exit::Ok)
}
