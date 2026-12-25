use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Instant;

use crate::catalog::Catalog;
use crate::dates;
use crate::fsutil;
use crate::progress::Progress;

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Granularity {
    Year,
    Month,
    Week,
}

impl Granularity {
    pub fn as_str(self) -> &'static str {
        match self {
            Granularity::Year => "year",
            Granularity::Month => "month",
            Granularity::Week => "week",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TimelineItem {
    pub hash: String,
    pub path: String,
    pub kind: String,
    pub size: i64,
    pub taken_at: Option<String>,
    pub taken_src: String,
}

#[derive(Debug, Serialize)]
pub struct TimelineGroup {
    pub key: String,
    pub count: usize,
    pub bytes: i64,
    pub items: Vec<TimelineItem>,
}

#[derive(Debug, Serialize)]
pub struct TimelineReport {
    pub granularity: String,
    pub total_files: usize,
    pub dated: usize,
    pub undated: usize,
    pub sources: BTreeMap<String, usize>,
    pub groups: Vec<TimelineGroup>,
    pub html: String,
    pub manifest: String,
    pub elapsed_ms: u128,
}

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

fn file_url(path: &str) -> String {
    let p = path.replace('\\', "/");
    let mut out = if p.starts_with('/') {
        "file://".to_string()
    } else {
        "file:///".to_string()
    };
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn render_html(report: &TimelineReport) -> String {
    let mut nav = String::new();
    let mut body = String::new();
    for (i, group) in report.groups.iter().enumerate() {
        let id = format!("g{i}");
        nav.push_str(&format!(
            "<a href=\"#{id}\" class=\"chip\">{} <span>{}</span></a>",
            esc(&group.key),
            group.count
        ));
        let open = if i == 0 { " open" } else { "" };
        body.push_str(&format!(
            "<details id=\"{id}\"{open}><summary><b>{}</b> <span class=\"muted\">{} files</span></summary><div class=\"grid\">",
            esc(&group.key),
            group.count
        ));
        for item in &group.items {
            let url = file_url(&item.path);
            let name = item.path.rsplit(['/', '\\']).next().unwrap_or(&item.path);
            let title = esc(&item.path);
            if item.kind == "video" {
                body.push_str(&format!(
                    "<a class=\"tile video\" href=\"{url}\" title=\"{title}\"><video preload=\"none\" muted src=\"{url}\"></video><span>{}</span></a>",
                    esc(name)
                ));
            } else {
                body.push_str(&format!(
                    "<a class=\"tile\" href=\"{url}\" title=\"{title}\"><img loading=\"lazy\" src=\"{url}\" alt=\"{}\"><span>{}</span></a>",
                    esc(name),
                    esc(name)
                ));
            }
        }
        body.push_str("</div></details>");
    }
    let sources = report
        .sources
        .iter()
        .map(|(k, v)| format!("{}: {v}", esc(k)))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>sift date view</title>
<style>
  :root {{ color-scheme: light dark; }}
  body {{ font: 14px/1.4 system-ui, sans-serif; margin: 0; background: #f4f5f7; color: #1d2330; }}
  header {{ position: sticky; top: 0; z-index: 5; background: #fff; border-bottom: 1px solid #d8dde6; padding: 12px 20px; }}
  h1 {{ font-size: 18px; margin: 0 0 6px; }}
  .muted {{ color: #5a6475; font-size: 12px; }}
  nav {{ display: flex; gap: 6px; overflow-x: auto; padding: 8px 0 2px; }}
  .chip {{ white-space: nowrap; text-decoration: none; color: inherit; background: #e7ecf3; border-radius: 999px; padding: 3px 10px; font-size: 12px; }}
  .chip span {{ color: #5a6475; }}
  main {{ max-width: 1400px; margin: 0 auto; padding: 14px 20px 60px; }}
  details {{ background: #fff; border: 1px solid #d8dde6; border-radius: 10px; padding: 10px 12px; margin: 10px 0; }}
  summary {{ cursor: pointer; }}
  .grid {{ display: grid; grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); gap: 8px; margin-top: 10px; }}
  .tile {{ display: block; background: #eef1f5; border-radius: 8px; overflow: hidden; text-decoration: none; color: inherit; }}
  .tile img, .tile video {{ width: 100%; height: 130px; object-fit: cover; display: block; background: #e3e7ee; }}
  .tile span {{ display: block; font-size: 10px; padding: 4px 6px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
</style>
</head>
<body>
<header>
  <h1>sift date view — {granularity}</h1>
  <div class="muted">{total} files: {dated} dated, {undated} undated. Sources: {sources}. Virtual view; no files moved.</div>
  <nav>{nav}</nav>
</header>
<main>{body}</main>
</body>
</html>
"#,
        granularity = report.granularity,
        total = report.total_files,
        dated = report.dated,
        undated = report.undated,
        sources = sources,
        nav = nav,
        body = body,
    )
}

pub fn build(
    cat: &Catalog,
    out: &std::path::Path,
    granularity: Granularity,
    progress: &Progress,
) -> Result<TimelineReport> {
    let start = Instant::now();
    let files = cat.dated_media()?;
    progress.set_phase("group", files.len() as u64, "files");
    let mut dated = 0usize;
    let mut undated = 0usize;
    let mut sources: BTreeMap<String, usize> = BTreeMap::new();
    let mut buckets: BTreeMap<String, Vec<TimelineItem>> = BTreeMap::new();
    for file in files {
        progress.inc(1);
        let item = TimelineItem {
            hash: file.hash,
            path: file.path,
            kind: file.kind,
            size: file.size,
            taken_at: file.taken_at.clone(),
            taken_src: file.taken_src.clone(),
        };
        let date = file
            .taken_at
            .as_deref()
            .filter(|d| dates::parse_ymd(d).is_some());
        let key = match date {
            Some(date) => {
                dated += 1;
                if !file.taken_src.is_empty() && file.taken_src != "none" {
                    *sources.entry(file.taken_src.clone()).or_default() += 1;
                }
                match granularity {
                    Granularity::Year => date[..4].to_string(),
                    Granularity::Month => date[..7].to_string(),
                    Granularity::Week => dates::iso_week(date).unwrap_or_else(|| "undated".into()),
                }
            }
            None => {
                undated += 1;
                "undated".to_string()
            }
        };
        buckets.entry(key).or_default().push(item);
    }

    let mut groups: Vec<TimelineGroup> = Vec::new();
    let mut undated_items: Option<Vec<TimelineItem>> = None;
    for (key, mut items) in buckets {
        if key == "undated" {
            items.sort_by(|a, b| a.path.cmp(&b.path));
            undated_items = Some(items);
            continue;
        }
        items.sort_by(|a, b| {
            a.taken_at
                .cmp(&b.taken_at)
                .then_with(|| a.path.cmp(&b.path))
        });
        let bytes = items.iter().map(|i| i.size).sum();
        groups.push(TimelineGroup {
            key,
            count: items.len(),
            bytes,
            items,
        });
    }
    groups.sort_by(|a, b| b.key.cmp(&a.key));
    if let Some(items) = undated_items {
        groups.push(TimelineGroup {
            key: "undated".into(),
            count: items.len(),
            bytes: items.iter().map(|i| i.size).sum(),
            items,
        });
    }

    let html_path = out.join("dates").join("index.html");
    let manifest_path = out.join("manifests").join("dates.json");
    let mut report = TimelineReport {
        granularity: granularity.as_str().into(),
        total_files: dated + undated,
        dated,
        undated,
        sources,
        groups,
        html: html_path.to_string_lossy().into_owned(),
        manifest: manifest_path.to_string_lossy().into_owned(),
        elapsed_ms: 0,
    };
    progress.set_phase("html", 1, "file");
    let html = render_html(&report);
    fsutil::atomic_write(&html_path, html.as_bytes())?;
    progress.inc(1);
    report.elapsed_ms = start.elapsed().as_millis();
    fsutil::atomic_write(
        &manifest_path,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_escape_spaces_and_backslashes() {
        assert_eq!(
            file_url("/home/a b/x#1.jpg"),
            "file:///home/a%20b/x%231.jpg"
        );
        assert_eq!(file_url("C:\\Pics\\a.jpg"), "file:///C:/Pics/a.jpg");
    }
}
