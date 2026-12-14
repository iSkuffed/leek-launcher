//! LARP's `settings.ini`. The settings page is built from the file itself: each
//! key's comment gives its label, description, values and when it applies.
//!
//! The file is handled as bytes and a change replaces only the value's bytes,
//! so every other byte (comments, line ends, a byte order mark, a code page's
//! accented letter) stays as it was. The reading of a value follows LARP's own
//! reader (`crates/larp-hle/src/settings/file.rs`).

use anyhow::{Context as _, Result, bail};
use std::{ops::Range, path::Path};

#[derive(Debug, Default)]
pub struct Doc {
    pub sections: Vec<Section>,
    pub items: Vec<Item>,
}

#[derive(Debug)]
pub struct Section {
    pub name: String,
    /// The comment right above the `[name]` header.
    pub about: String,
}

#[derive(Debug)]
pub struct Item {
    pub section: String,
    pub key: String,
    pub label: String,
    pub about: String,
    /// "Takes effect …" from the comment, as written.
    pub effect: String,
    /// The environment variable that wins over this key.
    pub env: Option<String>,
    pub kind: Kind,
    pub value: String,
    /// Where the value's text lies in the file (with its quotes, if any).
    span: Range<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// Numeric steps, maybe after `default` / `off`.
    Slider(Vec<String>),
    Pick(Vec<String>),
    /// `default` or a folder.
    Folder,
    /// No `Values:` list: shown, not edited.
    Unknown,
}

const BOM: &[u8] = b"\xEF\xBB\xBF";

pub fn parse(bytes: &[u8]) -> Result<Doc> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        bail!("the file is UTF-16; save one change from the game's F10 menu to turn it into UTF-8");
    }
    let mut doc = Doc::default();
    let mut section = String::new();
    let mut comments: Vec<String> = Vec::new();
    let mut at = if bytes.starts_with(BOM) { BOM.len() } else { 0 };
    for line in bytes[at..].split_inclusive(|&b| b == b'\n') {
        let start = at;
        at += line.len();
        let trimmed = line.trim_ascii();
        match trimmed.first() {
            None => comments.clear(),
            Some(b';' | b'#') => {
                let text = String::from_utf8_lossy(&trimmed[1..]);
                comments.push(text.trim().to_owned());
            }
            Some(b'[') => {
                section = String::from_utf8_lossy(trimmed)
                    .trim_matches(['[', ']'])
                    .to_owned();
                doc.sections.push(Section {
                    name: section.clone(),
                    about: std::mem::take(&mut comments).join(" "),
                });
            }
            Some(_) => {
                let comment = std::mem::take(&mut comments).join(" ");
                let Some(eq) = line.iter().position(|&b| b == b'=') else {
                    continue;
                };
                let key = String::from_utf8_lossy(line[..eq].trim_ascii()).into_owned();
                let mut body = &line[eq + 1..];
                while let [rest @ .., b'\n' | b'\r'] = body {
                    body = rest;
                }
                let (range, value) = split_value(body);
                let offset = start + eq + 1;
                let span = offset + range.start..offset + range.end;
                add(&mut doc, section.clone(), key, &comment, value, span);
            }
        }
    }
    Ok(doc)
}

/// A key written twice counts once, with its last value, as LARP reads it.
fn add(
    doc: &mut Doc,
    section: String,
    key: String,
    comment: &str,
    value: String,
    span: Range<usize>,
) {
    if let Some(item) = doc.items.iter_mut().find(|i| i.key == key) {
        item.value = value;
        item.span = span;
        return;
    }
    let meta = Meta::parse(&key, comment);
    doc.items.push(Item {
        section,
        key,
        label: meta.label,
        about: meta.about,
        effect: meta.effect,
        env: meta.env,
        kind: meta.kind,
        value,
        span,
    });
}

/// The value's place within the text after `=`, and the value itself. A `;` or
/// `#` starts a comment, except inside a quoted value.
pub(super) fn split_value(body: &[u8]) -> (Range<usize>, String) {
    let is_comment = |b: &u8| matches!(b, b';' | b'#');
    let lead = body.len() - body.trim_ascii_start().len();
    let text = |range: Range<usize>| String::from_utf8_lossy(&body[range]).into_owned();
    if body.get(lead) == Some(&b'"') {
        let rest = &body[lead + 1..];
        let quotes = || {
            rest.iter()
                .enumerate()
                .filter(|(_, b)| **b == b'"')
                .map(|(i, _)| i)
        };
        let end = quotes()
            .find(|&i| {
                rest[i + 1..]
                    .trim_ascii_start()
                    .first()
                    .is_some_and(is_comment)
            })
            .or_else(|| {
                quotes()
                    .next_back()
                    .filter(|&i| rest[i + 1..].trim_ascii().is_empty())
            });
        if let Some(end) = end {
            return (lead..lead + end + 2, text(lead + 1..lead + 1 + end));
        }
    }
    let comment = body.iter().position(is_comment).unwrap_or(body.len());
    let value = body[..comment].trim_ascii();
    if value.is_empty() {
        return (0..0, String::new());
    }
    (lead..lead + value.len(), text(lead..lead + value.len()))
}

/// The value as LARP's own save writes it: quoted only when it would not read
/// back as itself.
fn written(value: &str) -> String {
    if value.contains([';', '#']) || value.trim() != value || value.starts_with('"') {
        format!("\"{value}\"")
    } else {
        value.to_owned()
    }
}

/// The file's bytes with `key` set to `value`.
pub fn set(bytes: &[u8], key: &str, value: &str) -> Result<Vec<u8>> {
    if value.contains(['\n', '\r']) {
        bail!("a value cannot span lines");
    }
    let doc = parse(bytes)?;
    let item = doc
        .items
        .iter()
        .find(|i| i.key == key)
        .with_context(|| format!("the file has no `{key}` key"))?;
    if item.value == value {
        return Ok(bytes.to_vec());
    }
    let mut new = written(value);
    if item.span.is_empty() {
        new.insert(0, ' ');
    }
    let mut out = bytes.to_vec();
    out.splice(item.span.clone(), new.into_bytes());
    Ok(out)
}

/// Sets one value in the file on disk. The file is read again first, so a
/// change made by the game's menu since it was loaded is kept.
pub fn write(path: &Path, key: &str, value: &str) -> Result<()> {
    let path = path.canonicalize()?;
    let old = std::fs::read(&path)?;
    let new = set(&old, key, value)?;
    // a value already as asked leaves the file untouched, mtime and all
    if new == old {
        return Ok(());
    }
    save(&path, &new)
}

/// Replaces `path` with `bytes` in one step, or makes it. The file keeps its mode.
pub fn save(path: &Path, bytes: &[u8]) -> Result<()> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let temp = path.with_extension("ini.new");
    std::fs::write(&temp, bytes)?;
    if let Ok(old) = path.metadata() {
        std::fs::set_permissions(&temp, old.permissions())?;
    }
    std::fs::rename(&temp, &path)?;
    Ok(())
}

struct Meta {
    label: String,
    about: String,
    effect: String,
    env: Option<String>,
    kind: Kind,
}

impl Meta {
    /// `Label. Description. Values: a, b, c. Takes effect … LARP_X wins over it.`
    fn parse(key: &str, comment: &str) -> Meta {
        let comment = comment.replace('`', "");
        let (head, tail) = comment.split_once("Values:").unwrap_or((&comment, ""));
        let head = head.trim();
        let (mut label, mut about) = match head.split_once(". ") {
            Some((label, about)) => (label.to_owned(), about.to_owned()),
            None => (head.trim_end_matches('.').to_owned(), String::new()),
        };
        if label.is_empty() {
            label = key.replace('_', " ");
        }
        // some layer keys' first sentence is too long for a row
        if label.len() > 40
            && let Some((short, _)) = label.split_once(" (")
        {
            about = format!("{label}. {about}");
            label = short.to_owned();
        }
        let split = tail.find("Takes effect").unwrap_or(tail.len());
        let (values, effect) = tail.split_at(split);
        let env = effect
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .find(|word| word.starts_with("LARP_"))
            .map(str::to_owned);
        Meta {
            label,
            about,
            effect: effect.trim().to_owned(),
            env,
            kind: kind(values.trim().trim_end_matches('.')),
        }
    }
}

fn kind(values: &str) -> Kind {
    if values.is_empty() {
        return Kind::Unknown;
    }
    // "a number (1 to 32)" keeps its range; other brackets are remarks
    let values = values.replace("a number (", "");
    let mut plain = String::new();
    let mut depth = 0;
    for c in values.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let mut choices: Vec<String> = Vec::new();
    for item in plain.split(',').map(str::trim) {
        let item = item.strip_prefix("or ").unwrap_or(item);
        if item.contains("folder") {
            return Kind::Folder;
        }
        let range = item.split_once(" to ").and_then(|(a, b)| {
            let (a, b) = (a.parse::<i32>().ok()?, b.parse::<i32>().ok()?);
            (a < b && b - a <= 200).then_some(a..=b)
        });
        match range {
            Some(range) => choices.extend(range.map(|n| n.to_string())),
            None if !item.is_empty() => choices.push(item.to_owned()),
            None => {}
        }
    }
    let numbers = choices.iter().filter(|c| *c != "default" && *c != "off");
    let numeric = numbers.clone().count() >= 2
        && numbers
            .clone()
            .all(|c| c.trim_end_matches(['%', 'x']).parse::<f64>().is_ok());
    if numeric {
        Kind::Slider(choices)
    } else {
        Kind::Pick(choices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/settings.ini");

    fn item<'a>(doc: &'a Doc, key: &str) -> &'a Item {
        doc.items.iter().find(|i| i.key == key).expect(key)
    }

    #[test]
    fn every_key_of_the_real_file_has_a_label_and_a_control() {
        let doc = parse(FIXTURE).unwrap();
        let sections: Vec<&str> = doc.sections.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(sections, ["picture", "untested", "layer"]);
        assert!(doc.items.len() > 100, "{}", doc.items.len());
        for i in &doc.items {
            assert!(!i.label.is_empty(), "{}", i.key);
            assert_ne!(i.kind, Kind::Unknown, "{}", i.key);
        }
        let distance = item(&doc, "object_detail_distance");
        assert_eq!(distance.label, "Object detail distance");
        assert_eq!(distance.about, "Distance scale of object detail.");
        assert_eq!(distance.effect, "Takes effect at once.");
        assert!(matches!(&distance.kind, Kind::Slider(c) if c.len() == 8 && c[0] == "default"));
        assert_eq!(item(&doc, "upscaler").env.as_deref(), Some("LARP_UPSCALER"));
        assert!(matches!(&item(&doc, "upscaler").kind, Kind::Pick(c) if c.len() == 5));
        assert!(matches!(&item(&doc, "gamma").kind, Kind::Slider(c) if c.len() == 32));
        assert!(
            matches!(&item(&doc, "keep_graphics_pipelines").kind, Kind::Pick(c) if c.len() == 3)
        );
        assert_eq!(item(&doc, "pipeline_cache_dir").kind, Kind::Folder);
        assert_eq!(
            item(&doc, "texture_distance_high_mat").label,
            "Texture distance, high mat."
        );
    }

    #[test]
    fn writing_every_value_back_changes_nothing() {
        let doc = parse(FIXTURE).unwrap();
        for i in &doc.items {
            assert_eq!(
                set(FIXTURE, &i.key, &i.value).unwrap(),
                FIXTURE,
                "{}",
                i.key
            );
        }
    }

    #[test]
    fn changing_a_value_alters_exactly_one_line() {
        let out = set(FIXTURE, "object_detail_distance", "1.5").unwrap();
        let before: Vec<&[u8]> = FIXTURE.split(|&b| b == b'\n').collect();
        let after: Vec<&[u8]> = out.split(|&b| b == b'\n').collect();
        assert_eq!(before.len(), after.len());
        let changed: Vec<&[u8]> = before
            .iter()
            .zip(&after)
            .filter(|(a, b)| a != b)
            .map(|(_, b)| *b)
            .collect();
        assert_eq!(changed, [b"object_detail_distance = 1.5".as_slice()]);
        assert_eq!(
            item(&parse(&out).unwrap(), "object_detail_distance").value,
            "1.5"
        );
    }

    #[test]
    fn resetting_a_setting_changes_only_that_keys_value_bytes() {
        let out = set(FIXTURE, "object_detail_distance", "default").unwrap();
        let before: Vec<&[u8]> = FIXTURE.split(|&b| b == b'\n').collect();
        let after: Vec<&[u8]> = out.split(|&b| b == b'\n').collect();
        let changed: Vec<&[u8]> = before
            .iter()
            .zip(&after)
            .filter(|(a, b)| a != b)
            .map(|(_, b)| *b)
            .collect();
        assert_eq!(changed, [b"object_detail_distance = default".as_slice()]);
        assert_eq!(
            item(&parse(&out).unwrap(), "object_detail_distance").value,
            "default"
        );
    }

    #[test]
    fn odd_bytes_line_ends_comments_and_quotes_survive() {
        let file = b"\xEF\xBB\xBF; caf\xE9\r\n[a]\r\nx = 1 ; mine\r\ny =\r\nz = \"a;b\" # q\r\nx=2";
        assert_eq!(
            set(file, "x", "3").unwrap(),
            b"\xEF\xBB\xBF; caf\xE9\r\n[a]\r\nx = 1 ; mine\r\ny =\r\nz = \"a;b\" # q\r\nx=3"
        );
        assert_eq!(
            set(file, "y", "on").unwrap(),
            b"\xEF\xBB\xBF; caf\xE9\r\n[a]\r\nx = 1 ; mine\r\ny = on\r\nz = \"a;b\" # q\r\nx=2"
        );
        assert_eq!(item(&parse(file).unwrap(), "z").value, "a;b");
        assert_eq!(
            set(file, "z", "D:\\C# games").unwrap(),
            b"\xEF\xBB\xBF; caf\xE9\r\n[a]\r\nx = 1 ; mine\r\ny =\r\nz = \"D:\\C# games\" # q\r\nx=2"
        );
        assert!(set(file, "missing", "1").is_err());
        assert!(set(file, "x", "1\ny = 2").is_err());
    }

    #[test]
    fn writing_to_disk_replaces_only_the_value() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-ini");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, FIXTURE).unwrap();
        write(&path, "vignette", "on").unwrap();
        let out = std::fs::read(&path).unwrap();
        assert_eq!(item(&parse(&out).unwrap(), "vignette").value, "on");
        assert_eq!(out.len(), FIXTURE.len() - 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn changing_any_one_key_leaves_every_other_byte_alone() {
        let doc = parse(FIXTURE).unwrap();
        for i in &doc.items {
            let out = set(FIXTURE, &i.key, "changed value").unwrap();
            let tail = FIXTURE.len() - i.span.end;
            assert_eq!(out[..i.span.start], FIXTURE[..i.span.start], "{}", i.key);
            assert_eq!(out[out.len() - tail..], FIXTURE[i.span.end..], "{}", i.key);
        }
    }

    #[test]
    fn default_values_and_unknown_keys_survive_a_change() {
        let file = b"[a]\nx = default\nmine = 7 ; keep\n; note\ny = default\n";
        assert_eq!(
            set(file, "y", "3").unwrap(),
            b"[a]\nx = default\nmine = 7 ; keep\n; note\ny = 3\n"
        );
    }

    #[test]
    fn writing_the_value_already_there_touches_nothing_on_disk() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-ini-same");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.ini");
        std::fs::write(&path, FIXTURE).unwrap();
        let before = path.metadata().unwrap().modified().unwrap();
        let doc = parse(FIXTURE).unwrap();
        let first = doc.items.first().unwrap();
        write(&path, &first.key, &first.value).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), FIXTURE);
        assert_eq!(path.metadata().unwrap().modified().unwrap(), before);
        assert!(!dir.join("settings.ini.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
