//! Turns a reference web page into Markdown without losing its settings tables or notes.

use crate::sync_wf2::{is_video_ext, media_filename, page_slug};
use scraper::{ElementRef, Html, Node, Selector};
use std::path::Path;
use url::Url;

pub(crate) fn render_page_markdown(page_url: &Url, doc: &Html) -> String {
    let mut out = String::new();
    let title_sel = Selector::parse("title").unwrap();
    let title = doc
        .select(&title_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_else(|| page_slug(page_url));

    out.push_str(&format!("# {title}\n\n"));
    out.push_str(&format!("<!-- source: {page_url} -->\n\n"));

    let main_sel = Selector::parse("main").unwrap();
    let body_sel = Selector::parse("body").unwrap();
    let root_el = doc
        .select(&main_sel)
        .next()
        .or_else(|| doc.select(&body_sel).next());

    if let Some(el) = root_el {
        walk_node(page_url, el, &mut out);
    }
    out
}

fn walk_node(page_url: &Url, el: ElementRef<'_>, out: &mut String) {
    let tag = el.value().name();
    match tag {
        "script" | "style" | "nav" | "footer" => return,
        "h1" | "h2" | "h3" | "h4" => {
            let level = tag[1..].parse::<usize>().unwrap_or(2);
            let text = clean_text(&el.text().collect::<String>());
            if !text.is_empty() {
                out.push_str(&format!("\n{} {text}\n\n", "#".repeat(level)));
            }
            return;
        }
        "table" => {
            render_table(page_url, el, out);
            return;
        }
        "p" => {
            let mut buf = String::new();
            collect_inline(page_url, el, &mut buf);
            let trimmed = buf.trim();
            if !trimmed.is_empty() {
                out.push_str(trimmed);
                out.push_str("\n\n");
            }
            return;
        }
        "li" => {
            let mut buf = String::new();
            collect_inline(page_url, el, &mut buf);
            let trimmed = buf.trim();
            if !trimmed.is_empty() {
                out.push_str(&format!("- {trimmed}\n"));
            }
            return;
        }
        "img" => {
            if let Some(md) = format_img_md(page_url, el) {
                out.push_str(&md);
                out.push_str("\n\n");
            }
            return;
        }
        "video" => {
            let src = el.value().attr("src").or_else(|| {
                let s = Selector::parse("source[src]").unwrap();
                el.select(&s).next().and_then(|c| c.value().attr("src"))
            });
            if let Some(src) = src {
                if let Ok(u) = page_url.join(src) {
                    let fname = media_filename(&u);
                    let stem = Path::new(&fname)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(&fname);
                    out.push_str(&format!(
                        "[Video: {fname}](../media/videos/{fname})\n\n![Contact sheet: {stem}](../media/video_frames/{stem}/contact_sheet.png)\n\n"
                    ));
                }
            }
            return;
        }
        _ => {}
    }

    // Text that sits straight in a box (notes, tips, captions) still belongs on the page.
    let mut loose = String::new();
    for child in el.children() {
        match (child.value(), ElementRef::wrap(child)) {
            (Node::Text(t), _) => loose.push_str(&t.text),
            (_, Some(c)) if is_inline(c.value().name()) => collect_inline_child(page_url, c, &mut loose),
            (_, Some(c)) => {
                flush_loose(&mut loose, out);
                walk_node(page_url, c, out);
            }
            _ => {}
        }
    }
    flush_loose(&mut loose, out);
}

fn is_inline(tag: &str) -> bool {
    matches!(tag, "a" | "abbr" | "b" | "br" | "code" | "em" | "i" | "kbd" | "small" | "span" | "strong" | "sub" | "sup")
}

fn flush_loose(loose: &mut String, out: &mut String) {
    let text = clean_text(&std::mem::take(loose));
    if !text.is_empty() {
        out.push_str(&text);
        out.push_str("\n\n");
    }
}

/// Writes a table as Markdown. Cells keep their images, keys and links on one line. A table
/// without a heading row gets an empty one, because Markdown tables cannot do without it.
fn render_table(page_url: &Url, table: ElementRef<'_>, out: &mut String) {
    let row_sel = Selector::parse("tr").unwrap();
    let mut rows: Vec<(bool, Vec<String>)> = Vec::new();
    for tr in table.select(&row_sel) {
        let cells: Vec<ElementRef<'_>> = tr
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|c| matches!(c.value().name(), "td" | "th"))
            .collect();
        if cells.is_empty() {
            continue;
        }
        let heading = cells.iter().all(|c| c.value().name() == "th");
        let mut row = Vec::new();
        for cell in &cells {
            let mut buf = String::new();
            collect_inline(page_url, *cell, &mut buf);
            row.push(clean_text(&buf).replace('|', "\\|"));
            let span: usize = cell.value().attr("colspan").and_then(|v| v.parse().ok()).unwrap_or(1);
            row.extend((1..span.min(20)).map(|_| String::new()));
        }
        rows.push((heading, row));
    }
    let width = rows.iter().map(|(_, r)| r.len()).max().unwrap_or(0);
    if width == 0 {
        return;
    }
    if !rows[0].0 {
        rows.insert(0, (true, Vec::new()));
    }
    for (i, (_, mut row)) in rows.into_iter().enumerate() {
        row.resize(width, String::new());
        out.push_str(&format!("| {} |\n", row.join(" | ")));
        if i == 0 {
            out.push_str(&format!("|{}\n", " --- |".repeat(width)));
        }
    }
    out.push('\n');
}

fn collect_inline(page_url: &Url, el: ElementRef<'_>, out: &mut String) {
    for child in el.children() {
        if let Node::Text(t) = child.value() {
            out.push_str(&t.text);
        } else if let Some(child_el) = ElementRef::wrap(child) {
            collect_inline_child(page_url, child_el, out);
        }
    }
}

fn collect_inline_child(page_url: &Url, el: ElementRef<'_>, out: &mut String) {
    match el.value().name() {
        "script" | "style" => {}
        "br" => out.push(' '),
        "img" => out.push_str(&format_img_md(page_url, el).unwrap_or_default()),
        "code" | "kbd" => {
            let t = clean_text(&el.text().collect::<String>());
            out.push_str(&format!("`{t}`"));
        }
        "strong" | "b" => {
            let t = clean_text(&el.text().collect::<String>());
            out.push_str(&format!("**{t}**"));
        }
        "a" => {
            let t = clean_text(&el.text().collect::<String>());
            match el.value().attr("href") {
                Some(href) => out.push_str(&format!("[{t}]({href})")),
                None => out.push_str(&t),
            }
        }
        "p" | "div" | "li" | "ul" | "ol" => {
            out.push(' ');
            collect_inline(page_url, el, out);
            out.push(' ');
        }
        _ => collect_inline(page_url, el, out),
    }
}

fn format_img_md(page_url: &Url, el: ElementRef<'_>) -> Option<String> {
    let src = el.value().attr("src")?;
    let u = page_url.join(src).ok()?;
    let fname = media_filename(&u);
    let alt = el.value().attr("alt").unwrap_or("").trim();
    if is_video_ext(&fname.to_ascii_lowercase()) {
        let stem = Path::new(&fname)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&fname);
        Some(format!(
            "[Animated clip: {fname}](../media/videos/{fname}) ![Contact sheet: {stem}](../media/video_frames/{stem}/contact_sheet.png)"
        ))
    } else {
        Some(format!("![{alt}](../media/images/{fname})"))
    }
}

fn clean_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(body: &str) -> String {
        let url = Url::parse("https://example.test/page.html").unwrap();
        render_page_markdown(&url, &Html::parse_document(&format!("<title>T</title><main>{body}</main>")))
    }

    #[test]
    fn tables_and_loose_notes_survive() {
        let md = render(
            "<table><tr><th>Key</th><th>Action</th></tr>\
             <tr><td><kbd>G</kbd></td><td>Drop to <b>ground</b> | align</td></tr></table>\
             <div>Tip: <b>hold</b> Shift<p>Next</p></div>",
        );
        assert!(md.contains("| Key | Action |\n| --- | --- |\n| `G` | Drop to **ground** \\| align |\n"), "{md}");
        assert!(md.contains("Tip: **hold** Shift\n\nNext"), "{md}");
    }

    #[test]
    fn negative_uneven_or_empty_tables_stay_valid() {
        let md = render("<table></table><table><tr><td>a</td></tr><tr><td colspan=2>b</td><td>c</td></tr></table>");
        assert!(md.contains("|  |  |  |\n| --- | --- | --- |\n| a |  |  |\n| b |  | c |\n"), "{md}");
    }
}
