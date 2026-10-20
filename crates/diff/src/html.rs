//! The evidence page as a standalone HTML document, rendered from its
//! markdown so the two never disagree (`docs/validation.html` beside
//! `docs/validation.md`).
//!
//! Headings get GitHub's anchor ids, so the page's in-page links work.
//! Images, and links to the evidence files beside the page in
//! `docs/validation/` (data and scene files), stay relative: they come from
//! the same generation as the page's numbers. Every other relative link
//! (source files, the design document, directories) points at `main` on
//! GitHub, so it works from a checkout or a static host alike.

use std::collections::HashMap;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd};

/// The repository relative links resolve against.
pub const REPOSITORY: &str = "https://github.com/ungerik/warp-sim";

/// The branch relative links point at.
const BRANCH: &str = "main";

const STYLE: &str = "\
body { margin: 0; color: #1f2328; background: #fff;
  font: 16px/1.55 -apple-system, BlinkMacSystemFont, \"Segoe UI\", Helvetica, Arial, sans-serif; }
main { max-width: 1012px; margin: 0 auto; padding: 32px 24px 64px; }
h1, h2, h3 { line-height: 1.25; margin: 1.6em 0 0.6em; }
h1, h2 { border-bottom: 1px solid #d1d9e0; padding-bottom: 0.3em; }
a { color: #0969da; text-decoration: none; }
a:hover { text-decoration: underline; }
img { max-width: 100%; height: auto; }
table { border-collapse: collapse; display: block; overflow-x: auto; margin: 1em 0; }
th, td { border: 1px solid #d1d9e0; padding: 6px 12px; }
th { background: #f6f8fa; }
code { font: 85% ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  background: #eff1f3; padding: 0.15em 0.35em; border-radius: 6px; }
pre { background: #f6f8fa; padding: 16px; overflow-x: auto; border-radius: 6px; }
pre code { background: none; padding: 0; }
summary { cursor: pointer; }
";

/// GitHub's anchor for a heading: lower case, punctuation dropped, spaces
/// as hyphens.
fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// `target`, relative to `docs/`, as a URL on GitHub; `None` for targets
/// that stay as they are (absolute URLs, in-page anchors, evidence files in
/// `docs/validation/`, and paths leaving the repository).
fn github_url(target: &str) -> Option<String> {
    if target.is_empty() || target.starts_with('#') || target.contains("://") {
        return None;
    }
    if target.starts_with("mailto:") {
        return None;
    }
    let (path, fragment) = match target.split_once('#') {
        Some((path, fragment)) => (path, format!("#{fragment}")),
        None => (target, String::new()),
    };
    let mut parts: Vec<&str> = vec!["docs"];
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    let directory = path.ends_with('/');
    if !directory && parts.starts_with(&["docs", "validation"]) {
        return None;
    }
    let kind = if directory { "tree" } else { "blob" };
    Some(format!(
        "{REPOSITORY}/{kind}/{BRANCH}/{}{fragment}",
        parts.join("/")
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Renders `markdown` (the evidence page) as a complete HTML document.
pub fn page(markdown: &str) -> String {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let mut events: Vec<Event> = Parser::new_ext(markdown, options).collect();
    let mut title = None;
    let mut seen: HashMap<String, usize> = HashMap::new();
    for i in 0..events.len() {
        match &events[i] {
            Event::Start(Tag::Heading { id: None, .. }) => {
                let text: String = events[i + 1..]
                    .iter()
                    .take_while(|e| !matches!(e, Event::End(TagEnd::Heading(_))))
                    .filter_map(|e| match e {
                        Event::Text(t) | Event::Code(t) => Some(t.as_ref()),
                        _ => None,
                    })
                    .collect();
                title.get_or_insert_with(|| text.clone());
                // Repeated headings get -1, -2, ... as on GitHub.
                let base = slug(&text);
                let count = seen.entry(base.clone()).or_insert(0);
                let id = match *count {
                    0 => base,
                    n => format!("{base}-{n}"),
                };
                *count += 1;
                if let Event::Start(Tag::Heading { id: slot, .. }) = &mut events[i] {
                    *slot = Some(CowStr::from(id));
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                if let Some(url) = github_url(dest_url)
                    && let Event::Start(Tag::Link { dest_url, .. }) = &mut events[i]
                {
                    *dest_url = CowStr::from(url);
                }
            }
            _ => {}
        }
    }
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, events.into_iter());
    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>{}</title>
<style>
{STYLE}</style>
</head>
<body>
<!-- Rendered from validation.md by the diff crate (crates/diff/src/html.rs); edit the markdown, not this file. -->
<main>
{body}</main>
</body>
</html>
",
        escape(title.as_deref().unwrap_or("warp-sim"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_get_github_anchors() {
        assert_eq!(slug("The oracle's referees"), "the-oracles-referees");
        assert_eq!(
            slug("A black hole seen from 30 M"),
            "a-black-hole-seen-from-30-m"
        );
        assert_eq!(
            slug("The numbered sky, without gravity"),
            "the-numbered-sky-without-gravity"
        );
        let html = page("# Title\n\n## Speed\n\n## Speed\n\n[up](#speed)\n");
        assert!(html.contains("<title>Title</title>"), "{html}");
        assert!(html.contains("<h2 id=\"speed\">Speed</h2>"), "{html}");
        assert!(html.contains("<h2 id=\"speed-1\">Speed</h2>"), "{html}");
        assert!(html.contains("<a href=\"#speed\">up</a>"), "{html}");
    }

    #[test]
    fn relative_links_point_at_github_and_evidence_stays() {
        assert_eq!(
            github_url("../crates/diff/src/acceptance.rs").as_deref(),
            Some("https://github.com/ungerik/warp-sim/blob/main/crates/diff/src/acceptance.rs")
        );
        assert_eq!(
            github_url("designs/warp-sim.md#r13").as_deref(),
            Some("https://github.com/ungerik/warp-sim/blob/main/docs/designs/warp-sim.md#r13")
        );
        assert_eq!(
            github_url("validation/").as_deref(),
            Some("https://github.com/ungerik/warp-sim/tree/main/docs/validation")
        );
        assert_eq!(github_url("validation/data.json"), None);
        assert_eq!(github_url("validation/scenes/flat.json#x"), None);
        assert_eq!(github_url("https://doi.org/10.1/x"), None);
        assert_eq!(github_url("#sources"), None);
        assert_eq!(github_url("../../outside"), None);
        let html = page("![still](validation/images/a.png) [code](../crates/x.rs)\n");
        assert!(html.contains("src=\"validation/images/a.png\""), "{html}");
        assert!(
            html.contains("href=\"https://github.com/ungerik/warp-sim/blob/main/crates/x.rs\""),
            "{html}"
        );
    }

    #[test]
    fn tables_and_raw_html_pass_through() {
        let md = "| a | b |\n|:---:|---|\n| 1 | 2 |\n\n<details><summary>More</summary>\n\n| c |\n|---|\n| 3 |\n\n</details>\n";
        let html = page(md);
        assert!(
            html.contains("<th style=\"text-align: center\">a</th>"),
            "{html}"
        );
        assert!(html.contains("<details><summary>More</summary>"), "{html}");
        assert!(html.contains("<td>3</td>"), "{html}");
    }
}
