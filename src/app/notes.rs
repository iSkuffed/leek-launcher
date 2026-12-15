//! Release notes: GitHub's Markdown, drawn with the launcher's fonts.

use crate::style;
use eframe::egui::{self, Color32, RichText};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, TextMergeStream};

#[derive(Debug, Default, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
    /// Always a web address.
    link: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
struct Line {
    heading: bool,
    /// How many lists it sits in.
    depth: usize,
    /// The bullet or number of a list item, on its first line.
    marker: String,
    spans: Vec<Span>,
}

/// `page` is the release's web page, which says what `#123` belongs to.
pub(super) fn show(ui: &mut egui::Ui, notes: &str, page: &str) {
    let repo = page.split_once("/releases/").map(|(repo, _)| repo);
    for line in parse(notes, repo) {
        if line.heading {
            ui.add_space(6.0);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(14.0 * line.depth.saturating_sub(1) as f32);
            if line.depth > 0 {
                let marker = RichText::new(&line.marker).size(13.0).color(style::DIM);
                ui.add_sized([18.0, 0.0], egui::Label::new(marker));
            }
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    for span in &line.spans {
                        draw(ui, span, line.heading);
                    }
                })
            });
        });
    }
}

fn draw(ui: &mut egui::Ui, span: &Span, heading: bool) {
    let mut text = RichText::new(&span.text);
    text = match heading {
        true => text.font(style::head(19.0)),
        false => text.size(13.0),
    };
    if span.italic {
        text = text.italics();
    }
    if span.code {
        text = text.code();
    }
    match &span.link {
        Some(url) => {
            ui.hyperlink_to(text.color(style::PINK).underline(), url)
                .on_hover_text(url);
        }
        None => {
            // there is no bold font, so bold is brighter than the rest
            let color = match (heading, span.bold) {
                (true, _) => style::TEXT,
                (false, true) => Color32::WHITE,
                (false, false) => style::DIM,
            };
            ui.add(egui::Label::new(text.color(color)).wrap());
        }
    }
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Text cut into (piece, is a web address), for addresses written bare.
fn addresses(mut text: &str) -> Vec<(&str, bool)> {
    let mut pieces = Vec::new();
    while let Some(start) = ["https://", "http://"]
        .iter()
        .filter_map(|scheme| text.find(scheme))
        .min()
    {
        let rest = &text[start..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        // the full stop after an address ends the sentence, not the address
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '"', '\'']);
        pieces.extend([(&text[..start], false), (url, true)]);
        text = &rest[url.len()..];
    }
    pieces.push((text, false));
    pieces.retain(|(piece, _)| !piece.is_empty());
    pieces
}

/// Text cut into (piece, issue number), for `#123` written in the notes.
fn issues(text: &str) -> Vec<(&str, Option<&str>)> {
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, _) in text.match_indices('#') {
        let rest = &text[at + 1..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let before = text[..at].chars().next_back();
        if digits > 0 && before.is_none_or(|c| c.is_whitespace() || c == '(') {
            let stop = at + 1 + digits;
            parts.push((&text[from..at], None));
            parts.push((&text[at..stop], Some(&text[at + 1..stop])));
            from = stop;
        }
    }
    parts.push((&text[from..], None));
    parts.retain(|(piece, _)| !piece.is_empty());
    parts
}

fn end(lines: &mut Vec<Line>, line: &mut Line, depth: usize) {
    if !line.spans.is_empty() {
        line.depth = depth;
        lines.push(std::mem::take(line));
    }
}

/// Lines of the notes. Tables are download lists, so they are left to the web
/// page, as are pictures and HTML.
fn parse(notes: &str, repo: Option<&str>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line = Line::default();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let (mut bold, mut italic, mut link) = (false, false, None::<String>);
    let (mut table, mut code_block) = (false, false);
    let parser = Parser::new_ext(notes, Options::ENABLE_TABLES);
    for event in TextMergeStream::new(parser) {
        let span = |text: &str, code: bool, link: Option<String>| Span {
            text: text.to_owned(),
            bold,
            italic,
            code,
            link,
        };
        match event {
            Event::Start(Tag::Table(_)) => table = true,
            Event::End(TagEnd::Table) => table = false,
            _ if table => {}
            Event::Start(Tag::Heading { .. }) => line.heading = true,
            Event::Start(Tag::List(first)) => {
                end(&mut lines, &mut line, lists.len());
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                line.marker = match lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}.", *number - 1)
                    }
                    _ => "•".to_owned(),
                };
            }
            Event::Start(Tag::Strong) => bold = true,
            Event::End(TagEnd::Strong) => bold = false,
            Event::Start(Tag::Emphasis) => italic = true,
            Event::End(TagEnd::Emphasis) => italic = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                link = is_web(&dest_url).then(|| dest_url.into_string());
            }
            Event::End(TagEnd::Link) => link = None,
            Event::Start(Tag::CodeBlock(_)) => code_block = true,
            Event::End(TagEnd::CodeBlock) => code_block = false,
            Event::Text(text) if code_block => {
                for row in text.lines() {
                    line.spans.push(span(row, true, None));
                    end(&mut lines, &mut line, lists.len());
                }
            }
            Event::Text(text) if link.is_some() => {
                line.spans.push(span(&text, false, link.clone()));
            }
            Event::Text(text) => {
                for (piece, address) in addresses(&text) {
                    if address {
                        let url = Some(piece.to_owned());
                        line.spans.push(span(piece, false, url));
                        continue;
                    }
                    for (part, number) in issues(piece) {
                        let url = repo
                            .zip(number)
                            .map(|(repo, number)| format!("{repo}/issues/{number}"));
                        line.spans.push(span(part, false, url));
                    }
                }
            }
            Event::Code(text) => line.spans.push(span(&text, true, link.clone())),
            // GitHub keeps the line breaks of release notes
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => {
                end(&mut lines, &mut line, lists.len());
            }
            _ => {}
        }
    }
    end(&mut lines, &mut line, lists.len());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_notes_keep_formatting_and_links() {
        let lines = parse(
            "## `v1` out\n\n- **Fix:** see [the notes](http://x/y) at https://a.b/c_d_e (#12).\n\
             - *it* [no](file:///etc)\n\n| a |\n|---|\n| b |\n",
            Some("https://g/o/r"),
        );
        assert_eq!(lines.len(), 3);
        assert!(lines[0].heading && lines[0].spans[0].code);
        let item = &lines[1];
        assert_eq!((item.depth, item.marker.as_str()), (1, "•"));
        assert!(item.spans[0].bold);
        let links: Vec<_> = item
            .spans
            .iter()
            .filter_map(|s| s.link.as_deref())
            .collect();
        assert_eq!(
            links,
            ["http://x/y", "https://a.b/c_d_e", "https://g/o/r/issues/12"]
        );
        assert!(lines[2].spans[0].italic);
        assert!(lines[2].spans.iter().all(|s| s.link.is_none()));
    }
}
