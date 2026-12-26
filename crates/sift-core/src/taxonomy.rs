#![allow(non_upper_case_globals)]
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const default_threshold: f32 = 0.25;
pub const default_margin: f32 = 0.05;
pub const default_prompt_weight: f32 = 0.5;

#[derive(Debug, Clone)]
pub struct Category {
    pub name: String,
    #[allow(dead_code)]
    pub output: String,
    pub prompts: Vec<String>,
    pub examples: Vec<PathBuf>,
    pub threshold: f32,
    pub margin: f32,
    pub prompt_weight: f32,
}

#[derive(Debug, Clone)]
pub struct Taxonomy {
    #[allow(dead_code)]
    pub version: u32,
    pub categories: Vec<Category>,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaxonomySpec {
    pub version: u32,
    pub categories: Vec<CategorySpec>,
}

impl Default for TaxonomySpec {
    fn default() -> Self {
        Self {
            version: 1,
            categories: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct CategorySpec {
    pub name: String,
    pub output: Option<String>,
    pub description: Option<String>,
    pub prompts: Vec<String>,
    pub examples: Vec<String>,
    pub threshold: Option<f32>,
    pub margin: Option<f32>,
    pub prompt_weight: Option<f32>,
}

fn valid_output_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0')
}

pub fn repo_starter() -> &'static str {
    r#"# sift taxonomy. Edit categories, prompts, examples, thresholds, margins.
version = 1

[[categories]]
name = "memes"
prompts = [
  "a meme image with text captions overlaid",
  "a funny internet reaction image or joke picture",
]
threshold = 0.25
margin = 0.05

[[categories]]
name = "screenshots"
prompts = [
  "a screenshot of a phone, computer screen, or chat conversation",
  "a screenshot of an app, website, or game interface",
]
threshold = 0.25
margin = 0.05

[[categories]]
name = "scenery"
prompts = [
  "a landscape photo of nature, sky, mountains, beach, or sunset",
  "a scenic view of a street, building, or travel destination",
]
threshold = 0.25
margin = 0.05

[[categories]]
name = "food"
prompts = [
  "a photo of food on a plate or a drink",
  "a close-up photo of a meal or snack",
]
threshold = 0.25
margin = 0.05

[[categories]]
name = "people"
prompts = [
  "a photo of a person or a group of friends or family",
  "a selfie or portrait photo of someone",
]
threshold = 0.25
margin = 0.05

[[categories]]
name = "documents"
prompts = [
  "a photo of a document, receipt, form, or piece of paper",
  "a photo of a book page, note, or printed text",
]
threshold = 0.25
margin = 0.05

# Category with labeled example media instead of (or with) prompts:
# [[categories]]
# name = "family"
# examples = ["/path/to/labeled/family"]
# threshold = 0.25
# margin = 0.05
"#
}

pub fn load_spec(path: &Path) -> Result<TaxonomySpec> {
    if !path.exists() {
        return Ok(TaxonomySpec::default());
    }
    let text =
        fs::read_to_string(path).with_context(|| format!("read taxonomy {}", path.display()))?;
    toml::from_str(&text).context("parse taxonomy toml")
}

pub fn save_spec(path: &Path, spec: &TaxonomySpec) -> Result<TaxonomySpec> {
    let mut spec = spec.clone();
    if spec.version == 0 {
        spec.version = 1;
    }
    let body = toml::to_string_pretty(&spec).context("write taxonomy toml")?;
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, &body)?;
    let valid = load(&tmp);
    let _ = fs::remove_file(&tmp);
    valid?;
    crate::fsutil::atomic_write(path, body.as_bytes())?;
    load_spec(path)
}

pub fn init(out: &Path, force: bool) -> Result<PathBuf> {
    if out.exists() && !force {
        bail!("{} exists; pass --force to overwrite", out.display());
    }
    if let Some(parent) = out.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(out, repo_starter()).with_context(|| format!("write {}", out.display()))?;
    load(out)?;
    Ok(out.to_path_buf())
}

pub fn load(path: &Path) -> Result<Taxonomy> {
    let bytes = fs::read(path).with_context(|| format!("read taxonomy {}", path.display()))?;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    let text = std::str::from_utf8(&bytes).context("taxonomy is not utf-8")?;
    let raw: TaxonomySpec = toml::from_str(text).context("parse taxonomy toml")?;
    if raw.version != 1 {
        bail!("unsupported taxonomy version {}; expected 1", raw.version);
    }
    if raw.categories.is_empty() {
        bail!("taxonomy has no [[categories]]");
    }
    let mut names = HashSet::new();
    let mut outputs = HashSet::new();
    let mut categories = Vec::with_capacity(raw.categories.len());
    for raw_cat in raw.categories {
        let name = raw_cat.name.trim().to_string();
        if name.is_empty() {
            bail!("category name cannot be empty");
        }
        if name.eq_ignore_ascii_case("unknown") {
            bail!("category name 'unknown' is reserved for unmatched media");
        }
        if !names.insert(name.clone()) {
            bail!("duplicate category name {name:?}");
        }
        let output = raw_cat
            .output
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| name.clone());
        if !valid_output_name(&output) {
            bail!("invalid output folder name {output:?} for category {name:?}");
        }
        if !outputs.insert(output.clone()) {
            bail!("duplicate output folder name {output:?}");
        }
        let prompts: Vec<String> = raw_cat
            .prompts
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect();
        let examples: Vec<PathBuf> = raw_cat
            .examples
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .collect();
        if prompts.is_empty() && examples.is_empty() {
            bail!("category {name:?} needs prompts or examples");
        }
        let threshold = raw_cat.threshold.unwrap_or(default_threshold);
        let margin = raw_cat.margin.unwrap_or(default_margin);
        let prompt_weight = raw_cat.prompt_weight.unwrap_or(default_prompt_weight);
        if !(threshold.is_finite() && (0.0..=1.0).contains(&threshold)) {
            bail!("category {name:?}: threshold must be between 0 and 1");
        }
        if !(margin.is_finite() && (0.0..=1.0).contains(&margin)) {
            bail!("category {name:?}: margin must be between 0 and 1");
        }
        if !(prompt_weight.is_finite() && (0.0..=1.0).contains(&prompt_weight)) {
            bail!("category {name:?}: prompt_weight must be between 0 and 1");
        }
        if !prompts.is_empty() && !examples.is_empty() && !(0.0..=1.0).contains(&prompt_weight) {
            bail!("category {name:?}: bad prompt_weight");
        }
        // description is accepted for user notes and unused by scoring
        let _ = raw_cat.description;
        categories.push(Category {
            name,
            output,
            prompts,
            examples,
            threshold,
            margin,
            prompt_weight,
        });
    }
    Ok(Taxonomy {
        version: raw.version,
        categories,
        hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_save_roundtrip() {
        let dir = std::env::temp_dir().join(format!("sift-taxspec-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("taxonomy.toml");
        let spec = TaxonomySpec {
            version: 1,
            categories: vec![CategorySpec {
                name: "cats".into(),
                prompts: vec!["a photo of a cat".into()],
                ..Default::default()
            }],
        };
        let saved = save_spec(&path, &spec).unwrap();
        assert_eq!(saved.categories[0].name, "cats");
        assert!(load(&path).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn starter_is_valid() {
        let dir = std::env::temp_dir().join(format!("sift-tax-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("taxonomy.toml");
        let _ = fs::remove_file(&p);
        let out = init(&p, false).unwrap();
        let t = load(&out).unwrap();
        assert_eq!(t.version, 1);
        assert!(t.categories.len() >= 3);
        assert!(init(&p, false).is_err());
        init(&p, true).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_taxonomy() {
        let dir = std::env::temp_dir().join(format!("sift-tax-bad-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cases = [
            ("version = 1\ncategories = []\n", "no"),
            (
                "version = 1\n[[categories]]\nname='a'\nprompts=['x']\n[[categories]]\nname='b'\noutput='a'\nprompts=['y']\n",
                "duplicate output",
            ),
            (
                "version = 1\n[[categories]]\nname='a'\noutput='../x'\nprompts=['x']\n",
                "invalid output",
            ),
            ("version = 1\n[[categories]]\nname='a'\n", "needs prompts"),
            (
                "version = 1\n[[categories]]\nname='unknown'\nprompts=['x']\n",
                "reserved",
            ),
            (
                "version = 1\n[[categories]]\nname='a'\nprompts=['x']\nthreshold=2.0\n",
                "threshold",
            ),
            (
                "version = 2\n[[categories]]\nname='a'\nprompts=['x']\n",
                "version",
            ),
            (
                "version = 1\n[[categories]]\nname='a'\nprompts=['x']\nunknown_key=1\n",
                "parse taxonomy",
            ),
        ];
        for (i, (text, needle)) in cases.iter().enumerate() {
            let p = dir.join(format!("{i}.toml"));
            fs::write(&p, text).unwrap();
            let err = load(&p).unwrap_err();
            let msg = format!("{err:#}").to_lowercase();
            assert!(msg.contains(&needle.to_lowercase()), "{msg} lacks {needle}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn defaults_and_description() {
        let dir = std::env::temp_dir().join(format!("sift-tax-def-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.toml");
        fs::write(
            &p,
            "version = 1\n[[categories]]\nname='cats'\ndescription='notes'\nprompts=['a cat']\nexamples=['/tmp/x']\n",
        )
        .unwrap();
        let t = load(&p).unwrap();
        let c = &t.categories[0];
        assert_eq!(c.output, "cats");
        assert_eq!(c.threshold, default_threshold);
        assert_eq!(c.margin, default_margin);
        assert_eq!(c.prompt_weight, default_prompt_weight);
        assert_eq!(c.examples.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
