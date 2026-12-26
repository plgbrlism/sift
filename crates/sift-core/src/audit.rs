use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::catalog::Catalog;
use crate::dedup::Plan;
use crate::fsutil;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditFormat {
    Csv,
    Html,
}

#[derive(Debug, Serialize)]
pub struct AuditReport {
    pub format: String,
    pub path: String,
    pub actions: usize,
    pub manifests: usize,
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

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn val_str(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn manifest_summary(state: &Path, name: &str, fields: &[&str]) -> Option<Vec<(String, String)>> {
    let text = fs::read_to_string(state.join("manifests").join(name)).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let mut rows = Vec::new();
    for &f in fields {
        let p = f.split('.').collect::<Vec<_>>();
        let mut cur = &v;
        let mut ok = true;
        for seg in &p {
            match cur.get(*seg) {
                Some(next) => cur = next,
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if !ok {
            continue;
        }
        let display = if cur.is_array() {
            cur.as_array()
                .map(|a| a.len().to_string())
                .unwrap_or_default()
        } else {
            val_str(cur)
        };
        rows.push((f.replace('.', " "), display));
    }
    if rows.is_empty() { None } else { Some(rows) }
}

fn build_summaries(state: &Path) -> Vec<(String, Vec<(String, String)>)> {
    let specs: &[(&str, &[&str])] = &[
        (
            "scan.json",
            &[
                "report.files_found",
                "report.images",
                "report.videos",
                "errors",
            ],
        ),
        (
            "dates.json",
            &[
                "applied",
                "total_files",
                "dated",
                "undated",
                "placed",
                "copied",
                "hardlinked",
                "skipped",
                "skipped_dedup",
            ],
        ),
        (
            "dedup.plan.json",
            &["groups", "copies", "bytes_reclaimable", "errors"],
        ),
        (
            "dedup.apply.json",
            &[
                "groups",
                "placed",
                "copied",
                "hardlinked",
                "skipped",
                "conflicts",
                "errors",
            ],
        ),
        (
            "clean.json",
            &[
                "applied",
                "planned",
                "moved",
                "skipped",
                "bytes_moved",
                "errors",
            ],
        ),
        (
            "review.json",
            &["groups", "copies", "thumbs_ok", "thumbs_missing"],
        ),
        (
            "embed.json",
            &["model", "embedded", "failed", "pending", "errors"],
        ),
        (
            "cluster.json",
            &[
                "model",
                "clusters",
                "clustered_vectors",
                "singletons",
                "errors",
            ],
        ),
        (
            "classify.json",
            &["model", "classified", "unknown", "errors"],
        ),
        (
            "organize.json",
            &[
                "applied",
                "planned_files",
                "placed",
                "copied",
                "hardlinked",
                "skipped",
                "skipped_dedup",
                "errors",
            ],
        ),
        (
            "run.json",
            &[
                "applied",
                "files_scanned",
                "duplicate_groups",
                "embedded",
                "clusters",
                "classified",
                "organize_planned",
                "organize_placed",
            ],
        ),
    ];
    let mut out_rows = Vec::new();
    for (name, fields) in specs {
        if let Some(rows) = manifest_summary(state, name, fields) {
            out_rows.push((name.to_string(), rows));
        }
    }
    out_rows
}

fn load_reason_maps(state: &Path) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut copy_reasons: HashMap<String, String> = HashMap::new();
    if let Ok(text) = fs::read_to_string(state.join("manifests").join("dedup.plan.json"))
        && let Ok(plan) = serde_json::from_str::<Plan>(&text)
    {
        for g in &plan.groups {
            let reason = format!("duplicate ({}) of keeper {}", g.kind, g.keeper.path);
            for c in &g.copies {
                copy_reasons.insert(c.path.clone(), reason.clone());
            }
        }
    }
    let mut class_reasons: HashMap<String, String> = HashMap::new();
    if let Ok(text) = fs::read_to_string(state.join("manifests").join("classify.json"))
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(items) = v.get("items").and_then(|i| i.as_array())
    {
        for i in items {
            let hash = i.get("hash").and_then(|x| x.as_str()).unwrap_or("");
            if hash.is_empty() {
                continue;
            }
            let category = i
                .get("category")
                .and_then(|x| x.as_str())
                .unwrap_or("unknown");
            let score = i.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let margin = i.get("margin").and_then(|x| x.as_f64()).unwrap_or(0.0);
            let source = i.get("source").and_then(|x| x.as_str()).unwrap_or("");
            class_reasons.insert(
                hash.to_string(),
                format!(
                    "classified \"{category}\" (score {score:.4}, margin {margin:.4}, source {source})"
                ),
            );
        }
    }
    (copy_reasons, class_reasons)
}

fn reason_for(
    op: &str,
    kind: &str,
    src: &str,
    hash: &str,
    copy_reasons: &HashMap<String, String>,
    class_reasons: &HashMap<String, String>,
) -> String {
    if op.starts_with("quarantine:") || op.starts_with("clean:") {
        return copy_reasons
            .get(src)
            .cloned()
            .unwrap_or_else(|| format!("duplicate copy ({kind})"));
    }
    if op.starts_with("organize:") {
        return class_reasons
            .get(hash)
            .cloned()
            .unwrap_or_else(|| format!("classified as {kind}"));
    }
    if op.starts_with("cluster:") {
        return format!(
            "visual similarity cluster {} member (review only)",
            op.trim_start_matches("cluster:")
        );
    }
    if op.starts_with("move:dates:") {
        return format!("date bucket {kind}");
    }
    if op.starts_with("move:staging:") {
        return copy_reasons
            .get(src)
            .cloned()
            .unwrap_or_else(|| format!("duplicate copy ({kind}) moved to staging"));
    }
    if op.starts_with("move:") {
        return format!("moved file ({kind})");
    }
    if op.starts_with("dates:") {
        return format!("date bucket {kind}");
    }
    if op == "undo:move" {
        return "undo: moved file back to source".into();
    }
    if op == "undo" {
        return if src.is_empty() {
            "undo: removed sift-created copy".into()
        } else {
            "undo: restored from trash".into()
        };
    }
    format!("{op} ({kind})")
}

struct ActionRow {
    ts: String,
    id: i64,
    op_id: String,
    op: String,
    kind: String,
    status: String,
    hash: String,
    src: String,
    dst: String,
    meta: String,
    reason: String,
}

pub fn export(
    cat: &Catalog,
    state: &Path,
    format: AuditFormat,
    file: Option<PathBuf>,
) -> Result<AuditReport> {
    let (copy_reasons, class_reasons) = load_reason_maps(state);
    let entries = cat.journal_all()?;
    let mut rows = Vec::with_capacity(entries.len());
    for (ts, e) in entries {
        let kind =
            e.op.split_once(':')
                .map(|(_, k)| k.to_string())
                .unwrap_or_default();
        let reason = reason_for(&e.op, &kind, &e.src, &e.hash, &copy_reasons, &class_reasons);
        rows.push(ActionRow {
            ts,
            id: e.id,
            op_id: e.op_id,
            op: e.op,
            kind,
            status: e.status,
            hash: e.hash,
            src: e.src,
            dst: e.dst,
            meta: e.meta,
            reason,
        });
    }
    let summaries = build_summaries(state);
    let (ext, name) = match format {
        AuditFormat::Csv => ("csv", "audit.csv"),
        AuditFormat::Html => ("html", "audit.html"),
    };
    let path = file.unwrap_or_else(|| state.join("manifests").join(name));
    match format {
        AuditFormat::Csv => {
            let mut text = String::from("id,ts,op_id,op,kind,status,hash,src,dst,meta,reason\n");
            for r in &rows {
                let fields = [
                    r.id.to_string(),
                    r.ts.clone(),
                    r.op_id.clone(),
                    r.op.clone(),
                    r.kind.clone(),
                    r.status.clone(),
                    r.hash.clone(),
                    r.src.clone(),
                    r.dst.clone(),
                    r.meta.clone(),
                    r.reason.clone(),
                ];
                let line: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
                text.push_str(&line.join(","));
                text.push('\n');
            }
            fsutil::atomic_write(&path, text.as_bytes())?;
        }
        AuditFormat::Html => {
            let mut summary_html = String::new();
            for (name, fields) in &summaries {
                let mut kv = String::new();
                for (k, v) in fields {
                    kv.push_str(&format!("<tr><td>{}</td><td>{}</td></tr>", esc(k), esc(v)));
                }
                summary_html.push_str(&format!(
                    "<section class=\"card\"><h2>{}</h2><table class=\"kv\">{}</table></section>",
                    esc(name),
                    kv
                ));
            }
            let mut actions = String::new();
            for r in &rows {
                actions.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td><code>{}</code></td><td><span class=\"st st-{}\">{}</span></td><td>{}</td><td><code>{}</code></td><td><code>{}</code></td><td><code>{}</code></td><td>{}</td></tr>",
                    r.id,
                    esc(&r.ts),
                    esc(&r.op),
                    esc(&r.status),
                    esc(&r.status),
                    esc(&r.kind),
                    esc(&r.src),
                    esc(&r.dst),
                    esc(&r.hash),
                    esc(&r.reason)
                ));
            }
            let html = format!(
                r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>sift audit</title>
<style>
body {{ font: 14px/1.45 system-ui, sans-serif; margin: 0; background: #f4f5f7; color: #1d2330; }}
main {{ max-width: 1400px; margin: 0 auto; padding: 22px; }}
h1 {{ font-size: 21px; }} h2 {{ font-size: 15px; margin: 0 0 8px; }}
.cards {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(250px, 1fr)); gap: 12px; margin-bottom: 22px; }}
.card {{ background: #fff; border: 1px solid #d8dde6; border-radius: 10px; padding: 12px 14px; }}
table {{ border-collapse: collapse; width: 100%; background: #fff; }}
th, td {{ text-align: left; padding: 6px 8px; border-bottom: 1px solid #e3e7ee; vertical-align: top; }}
th {{ background: #eef1f5; position: sticky; top: 0; }}
code {{ font-size: 12px; word-break: break-all; }}
.kv td {{ border: 0; padding: 2px 4px; }}
.st {{ border-radius: 999px; padding: 1px 8px; font-size: 12px; background: #e7ecf3; }}
.st-ok {{ background: #d3f9d8; }} .st-failed {{ background: #ffe3e3; }} .st-intent {{ background: #fff3bf; }} .st-restored {{ background: #d0ebff; }}
.tablewrap {{ overflow-x: auto; border: 1px solid #d8dde6; border-radius: 10px; }}
</style></head><body><main>
<h1>sift audit</h1>
<p>{n} journal actions · {m} manifests · every action includes its reason</p>
<div class="cards">{summary_html}</div>
<div class="tablewrap"><table>
<thead><tr><th>id</th><th>time (UTC)</th><th>op</th><th>status</th><th>kind</th><th>src</th><th>dst</th><th>hash</th><th>reason</th></tr></thead>
<tbody>{actions}</tbody></table></div>
</main></body></html>
"#,
                n = rows.len(),
                m = summaries.len()
            );
            fsutil::atomic_write(&path, html.as_bytes())?;
        }
    }
    Ok(AuditReport {
        format: ext.to_string(),
        path: path.to_string_lossy().into_owned(),
        actions: rows.len(),
        manifests: summaries.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dedup::{FileRef, Group};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmpdir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("sift-audit-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn audit_csv_and_html_trace_reasons() {
        let dir = tmpdir("export");
        let out = dir.join("out");
        let state = out.clone();
        fs::create_dir_all(out.join("manifests")).unwrap();
        let mut cat = Catalog::open(&out.join(".sift").join("catalog.sqlite")).unwrap();
        let plan = Plan {
            groups: vec![Group {
                kind: "exact".into(),
                hash: "h1".into(),
                keeper: FileRef {
                    path: "/p/a.jpg".into(),
                    size: 3,
                    mtime_ns: 0,
                    hash: "h1".into(),
                },
                copies: vec![FileRef {
                    path: "/p/b.jpg".into(),
                    size: 3,
                    mtime_ns: 0,
                    hash: "h1".into(),
                }],
                review_only: false,
            }],
            ..Default::default()
        };
        fs::write(
            state.join("manifests").join("dedup.plan.json"),
            serde_json::to_string(&plan).unwrap(),
        )
        .unwrap();
        let classify = serde_json::json!({
            "items": [{
                "hash": "h1",
                "category": "family",
                "score": 0.8123,
                "margin": 0.1234,
                "source": "prompt"
            }]
        });
        fs::write(
            state.join("manifests").join("classify.json"),
            serde_json::to_string(&classify).unwrap(),
        )
        .unwrap();
        fs::write(
            out.join("manifests").join("scan.json"),
            serde_json::json!({"report": {"files_found": 2, "images": 2, "videos": 0}, "errors": []})
                .to_string(),
        )
        .unwrap();
        cat.insert_journal_meta(
            "op1",
            "quarantine:exact",
            "/p/b.jpg",
            "/out/q/b.jpg",
            "h1",
            "",
            "ok",
        )
        .unwrap();
        cat.insert_journal_meta(
            "op2",
            "organize:family",
            "/p/a.jpg",
            "/out/sorted/family/a.jpg",
            "h1",
            "",
            "ok",
        )
        .unwrap();
        cat.insert_journal_meta(
            "op3",
            "clean:exact",
            "/p/b.jpg",
            "/trash/b.jpg",
            "h1",
            "{}",
            "ok",
        )
        .unwrap();
        cat.insert_journal_meta(
            "op4",
            "cluster:c1",
            "/p/a.jpg",
            "/out/_review/clusters/c1/a.jpg",
            "h1",
            "",
            "ok",
        )
        .unwrap();
        cat.insert_journal_meta("op5", "undo", "", "/out/q/b.jpg", "h1", "", "ok")
            .unwrap();
        cat.insert_journal_meta("op6", "clean:exact", "/p/c.jpg", "", "h9", "", "failed")
            .unwrap();

        let rep = export(&cat, &out, AuditFormat::Csv, None).unwrap();
        assert_eq!(rep.actions, 6);
        assert!(rep.path.ends_with("audit.csv"));
        let csv = fs::read_to_string(&rep.path).unwrap();
        assert!(csv.starts_with("id,ts,op_id,op,kind,status,hash,src,dst,meta,reason\n"));
        assert!(csv.contains("duplicate (exact) of keeper /p/a.jpg"));
        assert!(csv.contains("classified \"\"family\"\""));
        assert!(csv.contains("visual similarity cluster c1"));
        assert!(csv.contains("undo: removed sift-created copy"));
        assert!(csv.contains("failed"));

        let rep_h = export(&cat, &out, AuditFormat::Html, None).unwrap();
        let html = fs::read_to_string(&rep_h.path).unwrap();
        assert!(html.contains("sift audit"));
        assert!(html.contains("scan.json"));
        assert!(html.contains("classified &quot;family&quot;"));
        assert!(html.contains("st-failed"));
        drop(cat);
        fs::remove_dir_all(&dir).unwrap();
    }
}
