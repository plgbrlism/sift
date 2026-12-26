use anyhow::{Context, Result, bail};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use crate::dedup::{FileRef, Group, Plan};
use crate::fsutil;
use crate::progress::Progress;
use crate::signature::load_image;

pub fn group_id(group: &Group) -> String {
    let mut h = blake3::Hasher::new();
    h.update(group.kind.as_bytes());
    h.update(b"\n");
    h.update(group.keeper.path.as_bytes());
    h.update(b"\n");
    for c in &group.copies {
        h.update(c.path.as_bytes());
        h.update(b"\n");
    }
    let hex = h.finalize().to_hex();
    format!("g-{}", &hex[..12])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionGroup {
    pub id: String,
    pub kind: String,
    pub keeper: String,
    pub copies: Vec<String>,
    #[serde(default)]
    pub decision: String,
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewGroup {
    pub id: String,
    pub kind: String,
    pub keeper: FileRef,
    pub copies: Vec<FileRef>,
    pub review_only: bool,
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionsFile {
    #[serde(default = "decisions_version")]
    pub version: u32,
    pub groups: Vec<DecisionGroup>,
}

fn decisions_version() -> u32 {
    2
}

#[derive(Debug, Clone)]
pub struct Decisions {
    pub version: u32,
    pub approved: HashSet<String>,
}

pub fn read_decisions(path: &Path, plan: &Plan) -> Result<Decisions> {
    let text =
        fs::read_to_string(path).with_context(|| format!("read decisions {}", path.display()))?;
    let decisions: DecisionsFile = serde_json::from_str(&text)
        .with_context(|| format!("parse decisions {}", path.display()))?;
    if !(0..=2).contains(&decisions.version) {
        bail!(
            "unsupported decisions version {} in {}; expected 1 or 2",
            decisions.version,
            path.display()
        );
    }
    let by_id: HashMap<String, &Group> = plan.groups.iter().map(|g| (group_id(g), g)).collect();
    let mut approved = HashSet::new();
    for d in &decisions.groups {
        let Some(current) = by_id.get(&d.id) else {
            bail!(
                "decision group {} is not in the current dedup plan; regenerate the review page",
                d.id
            );
        };
        let current_copies: Vec<String> = current.copies.iter().map(|c| c.path.clone()).collect();
        if current.keeper.path != d.keeper || current_copies != d.copies {
            bail!(
                "decision group {} does not match the current dedup plan; regenerate the review page",
                d.id
            );
        }
        if decisions.version >= 2 {
            for copy in &d.remove {
                if copy == &d.keeper || !current_copies.contains(copy) {
                    bail!("decision group {} has invalid remove path", d.id);
                }
                approved.insert(copy.clone());
            }
            match d.decision.as_str() {
                "" | "reject" => {}
                "approve" => {
                    approved.extend(current_copies.iter().cloned());
                }
                other => bail!(
                    "unknown decision {other:?} for group {} (expected approve or reject)",
                    d.id
                ),
            }
        } else {
            match d.decision.as_str() {
                "" | "reject" => {}
                "approve" => {
                    for c in &d.copies {
                        approved.insert(c.clone());
                    }
                }
                other => bail!(
                    "unknown decision {other:?} for group {} (expected approve or reject)",
                    d.id
                ),
            }
        }
    }
    Ok(Decisions {
        version: decisions.version,
        approved,
    })
}

/// Load approved copy paths from a decisions file, validating against the current plan.
pub fn approved_copies(path: &Path, plan: &Plan) -> Result<HashSet<String>> {
    Ok(read_decisions(path, plan)?.approved)
}

/// Load all duplicate groups with current per-copy decisions.
pub fn load_review_groups(plan_path: &Path, decisions_path: &Path) -> Result<Vec<ReviewGroup>> {
    let text = fs::read_to_string(plan_path)
        .with_context(|| format!("read plan {}", plan_path.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("parse plan {}", plan_path.display()))?;
    let decisions = if decisions_path.is_file() {
        Some(read_decisions(decisions_path, &plan)?)
    } else {
        None
    };
    let mut groups = Vec::with_capacity(plan.groups.len());
    for group in &plan.groups {
        let id = group_id(group);
        let remove = decisions
            .as_ref()
            .map(|d| {
                let copies: Vec<String> = group.copies.iter().map(|c| c.path.clone()).collect();
                if d.version >= 2 {
                    copies
                        .into_iter()
                        .filter(|path| d.approved.contains(path))
                        .collect()
                } else {
                    copies
                        .into_iter()
                        .filter(|path| d.approved.contains(path))
                        .collect()
                }
            })
            .unwrap_or_default();
        groups.push(ReviewGroup {
            id,
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            review_only: group.review_only,
            remove,
        });
    }
    Ok(groups)
}

/// Save per-copy review decisions atomically as schema version 2.
pub fn save_review_decisions(path: &Path, groups: &[DecisionGroup]) -> Result<()> {
    let mut clean = Vec::with_capacity(groups.len());
    for group in groups {
        let mut remove = Vec::new();
        for path in &group.remove {
            if *path != group.keeper && group.copies.contains(path) && !remove.contains(path) {
                remove.push(path.clone());
            }
        }
        clean.push(DecisionGroup {
            id: group.id.clone(),
            kind: group.kind.clone(),
            keeper: group.keeper.clone(),
            copies: group.copies.clone(),
            decision: String::new(),
            remove,
        });
    }
    let file = DecisionsFile {
        version: 2,
        groups: clean,
    };
    let body = format!(
        "{}
",
        serde_json::to_string_pretty(&file)?
    );
    fsutil::atomic_write(path, body.as_bytes())
}

pub struct ReviewOptions {
    pub plan: PathBuf,
    pub state: PathBuf,
}

#[derive(Debug, Serialize)]
pub struct ReviewReport {
    pub plan: String,
    pub html: String,
    pub decisions_path: String,
    pub groups: usize,
    pub copies: usize,
    pub thumbs_ok: usize,
    pub thumbs_missing: usize,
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

fn human_size(n: i64) -> String {
    let n = n.max(0) as f64;
    if n >= 1_073_741_824.0 {
        format!("{:.1} GB", n / 1_073_741_824.0)
    } else if n >= 1_048_576.0 {
        format!("{:.1} MB", n / 1_048_576.0)
    } else if n >= 1024.0 {
        format!("{:.1} KB", n / 1024.0)
    } else {
        format!("{} B", n as i64)
    }
}

fn ensure_thumb(path: &Path, dir: &Path) -> Option<String> {
    if fs::create_dir_all(dir).is_err() {
        return None;
    }
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return None,
    };
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key_data = format!("{}\0{}\0{mtime}", path.to_string_lossy(), meta.len());
    let name = format!("{}.jpg", &blake3::hash(key_data.as_bytes()).to_hex()[..16]);
    let thumb_path = dir.join(&name);
    if thumb_path.is_file() {
        return Some(name);
    }
    let img = load_image(path).ok()?;
    let thumb =
        image::DynamicImage::ImageRgba8(image::imageops::thumbnail(&img, 360, 360)).to_rgb8();
    let thumb = image::DynamicImage::ImageRgb8(thumb);
    let mut cursor = Cursor::new(Vec::new());
    thumb.write_to(&mut cursor, image::ImageFormat::Jpeg).ok()?;
    fsutil::atomic_write(&thumb_path, cursor.get_ref()).ok()?;
    Some(name)
}

fn template() -> &'static str {
    r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>sift review</title>
<style>
  :root { color-scheme: light dark; }
  body { font: 15px/1.45 system-ui, sans-serif; margin: 0; background: #f4f5f7; color: #1d2330; }
  header.top { position: sticky; top: 0; z-index: 5; background: #ffffff; border-bottom: 1px solid #d8dde6; padding: 14px 22px; display: flex; gap: 16px; align-items: center; flex-wrap: wrap; }
  h1 { font-size: 19px; margin: 0 16px 0 0; }
  .muted { color: #5a6475; font-size: 13px; }
  main { max-width: 1200px; margin: 0 auto; padding: 18px 22px 60px; }
  .group { background: #fff; border: 1px solid #d8dde6; border-radius: 12px; padding: 14px 16px; margin: 14px 0; }
  .group.approved { border-color: #2f9e44; box-shadow: 0 0 0 2px #2f9e4433; }
  .group.rejected { border-color: #c92a2a; opacity: .82; }
  .ghead { display: flex; gap: 12px; align-items: center; flex-wrap: wrap; margin-bottom: 10px; }
  .badge { background: #e7ecf3; border-radius: 999px; padding: 2px 10px; font-size: 12px; color: #334054; }
  .pairs { display: grid; gap: 12px; }
  .pair { display: grid; grid-template-columns: 1fr 1fr; gap: 12px; align-items: start; }
  @media (max-width: 760px) { .pair { grid-template-columns: 1fr; } }
  figure { margin: 0; background: #f7f8fa; border: 1px solid #e3e7ee; border-radius: 8px; padding: 8px; }
  figure img { width: 100%; max-height: 340px; object-fit: contain; display: block; background: #eef1f5; border-radius: 5px; }
  figcaption { font-size: 12px; color: #4a5568; margin-top: 6px; word-break: break-all; }
  .actions { display: flex; gap: 8px; margin-top: 10px; }
  button { font: inherit; border-radius: 8px; border: 1px solid #c2cad6; background: #fff; padding: 7px 13px; cursor: pointer; }
  button:hover { background: #f0f3f7; }
  button.approve.on { background: #2f9e44; border-color: #2f9e44; color: #fff; }
  button.reject.on { background: #c92a2a; border-color: #c92a2a; color: #fff; }
  button.primary { background: #1c6fd8; border-color: #1c6fd8; color: #fff; }
  .note { background: #eef5ff; border: 1px solid #c5dbf7; border-radius: 10px; padding: 10px 14px; margin: 12px 0; }
  .empty { padding: 30px; text-align: center; color: #5a6475; background: #fff; border-radius: 12px; border: 1px dashed #c2cad6; }
</style>
</head>
<body>
<header class="top">
  <h1>sift review</h1>
  <span class="muted" id="summary"></span>
  <button id="approve-all">Approve all</button>
  <button id="reject-all">Reject all</button>
  <button id="download" class="primary">Download decisions.json</button>
  <span class="muted">__DECISIONS_HINT__</span>
</header>
<main>
  <div class="note">Side-by-side previews of review-only matches. Approve a match to mark the listed copies as duplicates (dedup apply moves them to staging; dates sort skips them); reject to keep them as separate items. Decisions are stored in your browser until you download <code>review.decisions.json</code>; save it to the path above, then run <code>sift organize</code> again.</div>
  __CARDS__
  <div class="empty" id="empty" style="display:none">No review-only matches in the dedup plan.</div>
</main>
<script>
const groups = __DATA__;
const storageKey = "sift-review-decisions-__KEY__";
let decisions = {};
try { decisions = JSON.parse(localStorage.getItem(storageKey) || "{}") || {}; } catch (e) { decisions = {}; }
function refresh() {
  let approved = 0, rejected = 0;
  for (const g of groups) {
    const d = decisions[g.id] || "";
    if (d === "approve") approved++;
    if (d === "reject") rejected++;
    const card = document.querySelector(`.group[data-id="${CSS.escape(g.id)}"]`);
    if (!card) continue;
    card.classList.toggle("approved", d === "approve");
    card.classList.toggle("rejected", d === "reject");
    card.querySelector(".approve")?.classList.toggle("on", d === "approve");
    card.querySelector(".reject")?.classList.toggle("on", d === "reject");
  }
  document.getElementById("summary").textContent =
    `${groups.length} groups, ${approved} approved, ${rejected} rejected, ${groups.length - approved - rejected} undecided`;
}
function setDecision(id, value) {
  if (decisions[id] === value) delete decisions[id]; else decisions[id] = value;
  localStorage.setItem(storageKey, JSON.stringify(decisions));
  refresh();
}
for (const card of document.querySelectorAll(".group")) {
  const id = card.dataset.id;
  card.querySelector(".approve").addEventListener("click", () => setDecision(id, "approve"));
  card.querySelector(".reject").addEventListener("click", () => setDecision(id, "reject"));
}
document.getElementById("approve-all").addEventListener("click", () => {
  for (const g of groups) decisions[g.id] = "approve";
  localStorage.setItem(storageKey, JSON.stringify(decisions)); refresh();
});
document.getElementById("reject-all").addEventListener("click", () => {
  for (const g of groups) decisions[g.id] = "reject";
  localStorage.setItem(storageKey, JSON.stringify(decisions)); refresh();
});
document.getElementById("download").addEventListener("click", () => {
  const out = { version: 1, groups: groups.map(g => ({
    id: g.id, kind: g.kind, keeper: g.keeper, copies: g.copies,
    decision: decisions[g.id] || ""
  })).filter(g => g.decision !== "") };
  const blob = new Blob([JSON.stringify(out, null, 2) + "\n"], { type: "application/json" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "review.decisions.json";
  document.body.appendChild(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
});
if (groups.length === 0) document.getElementById("empty").style.display = "block";
refresh();
</script>
</body>
</html>
"#
}

/// Build the static review page and preview thumbnails for review-only groups.
pub fn review(opts: &ReviewOptions, progress: &Progress) -> Result<ReviewReport> {
    let start = Instant::now();
    progress.check_cancel()?;
    let text = fs::read_to_string(&opts.plan)
        .with_context(|| format!("read plan {}", opts.plan.display()))?;
    let plan: Plan = serde_json::from_str(&text)
        .with_context(|| format!("parse plan {}", opts.plan.display()))?;
    let groups: Vec<&Group> = plan.groups.iter().filter(|g| g.review_only).collect();
    let review_dir = opts.state.join("review");
    let thumbs_dir = review_dir.join("thumbs");
    fs::create_dir_all(&review_dir).with_context(|| format!("create {}", review_dir.display()))?;

    let mut unique_paths: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for g in &groups {
        for p in std::iter::once(&g.keeper.path).chain(g.copies.iter().map(|c| &c.path)) {
            if seen.insert(p.clone()) {
                unique_paths.push(p.clone());
            }
        }
    }
    progress.set_phase("previews", unique_paths.len() as u64, "images");
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(2)
        .build()
        .context("thumbnail pool")?;
    let thumbs: Vec<(String, Option<String>)> = pool.install(|| {
        unique_paths
            .par_iter()
            .map(|p| {
                let res = if progress.is_cancelled() {
                    None
                } else {
                    ensure_thumb(Path::new(p), &thumbs_dir)
                };
                progress.inc(1);
                (p.clone(), res)
            })
            .collect()
    });
    progress.check_cancel()?;
    let thumb_map: HashMap<String, Option<String>> = thumbs.into_iter().collect();
    let mut thumbs_ok = 0usize;
    let mut thumbs_missing = 0usize;
    for v in thumb_map.values() {
        if v.is_some() {
            thumbs_ok += 1;
        } else {
            thumbs_missing += 1;
        }
    }

    let mut cards = String::new();
    let mut data: Vec<DecisionGroup> = Vec::with_capacity(groups.len());
    for g in &groups {
        let id = group_id(g);
        let copies: Vec<String> = g.copies.iter().map(|c| c.path.clone()).collect();
        data.push(DecisionGroup {
            id: id.clone(),
            kind: g.kind.clone(),
            keeper: g.keeper.path.clone(),
            copies: copies.clone(),
            decision: String::new(),
            remove: Vec::new(),
        });
        cards.push_str(&format!(
            r#"<section class="group" data-id="{}"><div class="ghead"><strong>{}</strong><span class="badge">kind: {}</span><span class="badge">keeper: {}</span><span class="muted">{} copy(s)</span></div><div class="pairs">"#,
            esc(&id),
            esc(&id),
            esc(&g.kind),
            esc(&human_size(g.keeper.size)),
            g.copies.len()
        ));
        let keeper_img = match thumb_map.get(&g.keeper.path).and_then(|o| o.as_ref()) {
            Some(name) => format!(r#"<img loading="lazy" src="thumbs/{}" alt="keeper">"#, esc(name)),
            None => r#"<div class="muted" style="padding:40px;text-align:center">preview unavailable</div>"#.to_string(),
        };
        for c in &g.copies {
            let copy_img = match thumb_map.get(&c.path).and_then(|o| o.as_ref()) {
                Some(name) => format!(r#"<img loading="lazy" src="thumbs/{}" alt="copy">"#, esc(name)),
                None => r#"<div class="muted" style="padding:40px;text-align:center">preview unavailable</div>"#.to_string(),
            };
            cards.push_str(&format!(
                r#"<div class="pair"><figure>{}<figcaption><strong>keeper</strong> · {} · {}</figcaption></figure><figure>{}<figcaption><strong>copy</strong> · {} · {}</figcaption></figure></div>"#,
                keeper_img,
                esc(&human_size(g.keeper.size)),
                esc(&g.keeper.path),
                copy_img,
                esc(&human_size(c.size)),
                esc(&c.path)
            ));
        }
        cards.push_str(r#"</div><div class="actions"><button class="approve">Approve duplicate</button><button class="reject">Reject</button></div></section>"#);
    }
    let data_json = serde_json::to_string(&data)?;
    let key_hex = blake3::hash(opts.state.to_string_lossy().as_bytes())
        .to_hex()
        .to_string();
    let decisions_path = opts.state.join("manifests").join("review.decisions.json");
    let hint = format!(
        "Save decisions as {} then run <code>sift dedup apply</code> (or <code>sift dates --apply</code>)",
        esc(&decisions_path.to_string_lossy())
    );
    let html = template()
        .replace("__DECISIONS_HINT__", &hint)
        .replace("__CARDS__", &cards)
        .replace("__KEY__", &key_hex[..12])
        .replace("__DATA__", &data_json.replace("</", "<\\/"));
    let html_path = review_dir.join("index.html");
    fsutil::atomic_write(&html_path, html.as_bytes())?;
    let report = ReviewReport {
        plan: opts.plan.to_string_lossy().into_owned(),
        html: html_path.to_string_lossy().into_owned(),
        decisions_path: decisions_path.to_string_lossy().into_owned(),
        groups: groups.len(),
        copies: groups.iter().map(|g| g.copies.len()).sum(),
        thumbs_ok,
        thumbs_missing,
        elapsed_ms: start.elapsed().as_millis(),
    };
    let manifest = opts.state.join("manifests").join("review.json");
    fsutil::atomic_write(
        &manifest,
        format!("{}\n", serde_json::to_string_pretty(&report)?).as_bytes(),
    )?;
    Ok(report)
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
            std::env::temp_dir().join(format!("sift-review-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn group(a: &str, b: &str) -> Group {
        Group {
            kind: "similar".into(),
            hash: "x".into(),
            keeper: FileRef {
                path: a.into(),
                size: 3,
                mtime_ns: 0,
            },
            copies: vec![FileRef {
                path: b.into(),
                size: 3,
                mtime_ns: 0,
            }],
            review_only: true,
        }
    }

    #[test]
    fn approved_copies_validates_plan_and_decisions() {
        let dir = tmpdir("decisions");
        let plan = Plan {
            groups: vec![group("/p/a.jpg", "/p/b.jpg")],
            ..Default::default()
        };
        let id = group_id(&plan.groups[0]);
        let decisions = serde_json::json!({
            "version": 1,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        let path = dir.join("review.decisions.json");
        fs::write(&path, serde_json::to_string(&decisions).unwrap()).unwrap();
        let approved = approved_copies(&path, &plan).unwrap();
        assert!(approved.contains("/p/b.jpg"));
        assert_eq!(approved.len(), 1);

        let rejected = serde_json::json!({
            "version": 1,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "reject"
            }]
        });
        fs::write(&path, serde_json::to_string(&rejected).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).unwrap().is_empty());

        let stale = serde_json::json!({
            "version": 1,
            "groups": [{
                "id": "g-000000000000",
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "approve"
            }]
        });
        fs::write(&path, serde_json::to_string(&stale).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());

        let bad = serde_json::json!({
            "version": 1,
            "groups": [{
                "id": id,
                "kind": "similar",
                "keeper": "/p/a.jpg",
                "copies": ["/p/b.jpg"],
                "decision": "maybe"
            }]
        });
        fs::write(&path, serde_json::to_string(&bad).unwrap()).unwrap();
        assert!(approved_copies(&path, &plan).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn per_copy_decisions_save_and_validate() {
        let dir = tmpdir("v2");
        let plan = Plan {
            groups: vec![group("/p/a.jpg", "/p/b.jpg")],
            ..Default::default()
        };
        let id = group_id(&plan.groups[0]);
        let path = dir.join("review.decisions.json");
        save_review_decisions(
            &path,
            &[DecisionGroup {
                id: id.clone(),
                kind: "similar".into(),
                keeper: "/p/a.jpg".into(),
                copies: vec!["/p/b.jpg".into()],
                decision: String::new(),
                remove: vec!["/p/b.jpg".into()],
            }],
        )
        .unwrap();
        let approved = approved_copies(&path, &plan).unwrap();
        assert!(approved.contains("/p/b.jpg"));
        save_review_decisions(
            &path,
            &[DecisionGroup {
                id,
                kind: "similar".into(),
                keeper: "/p/a.jpg".into(),
                copies: vec!["/p/b.jpg".into()],
                decision: String::new(),
                remove: vec![],
            }],
        )
        .unwrap();
        assert!(approved_copies(&path, &plan).unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn review_writes_html_and_thumbnails() {
        let dir = tmpdir("html");
        let out = dir.join("out");
        fs::create_dir_all(out.join("manifests")).unwrap();
        let a = dir.join("a.png");
        let b = dir.join("b.png");
        let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(32, 24, |x, y| {
            image::Rgb([(x * 8) as u8, (y * 10) as u8, 80])
        }));
        img.save(&a).unwrap();
        img.save(&b).unwrap();
        let plan = Plan {
            groups: vec![group(&a.to_string_lossy(), &b.to_string_lossy())],
            ..Default::default()
        };
        let plan_path = out.join("manifests").join("dedup.plan.json");
        fs::write(&plan_path, serde_json::to_string(&plan).unwrap()).unwrap();
        let rep = review(
            &ReviewOptions {
                plan: plan_path,
                state: out.clone(),
            },
            &Progress::noop(),
        )
        .unwrap();
        assert_eq!(rep.groups, 1);
        assert_eq!(rep.copies, 1);
        assert_eq!(rep.thumbs_ok, 2);
        assert_eq!(rep.thumbs_missing, 0);
        let html = fs::read_to_string(&rep.html).unwrap();
        assert!(html.contains("sift review"));
        assert!(html.contains("Approve duplicate"));
        assert!(html.contains("thumbs/"));
        assert!(out.join("manifests").join("review.json").is_file());
        fs::remove_dir_all(&dir).unwrap();
    }
}
