use serde::Deserialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    dir: PathBuf,
    root: PathBuf,
    out: PathBuf,
    data: PathBuf,
    cache: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "sift-contract-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        let root = dir.join("root");
        let out = dir.join("out");
        let data = dir.join("data");
        let cache = dir.join("cache");
        fs::create_dir_all(&root).unwrap();
        Self {
            dir,
            root,
            out,
            data,
            cache,
        }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--out")
            .arg(&self.out)
            .arg("--data-dir")
            .arg(&self.data)
            .arg("--cache-dir")
            .arg(&self.cache)
            .args(["--progress", "never"])
            .args(args);
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    fn ok_json(&self, args: &[&str]) -> Value {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "sift {:?} exit {:?}: {}\n{}",
            args,
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        parse_one_json(&out.stdout)
    }

    fn root_arg(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    fn cmd_in_place(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_sift"));
        c.arg("--state-dir")
            .arg(&self.data)
            .arg("--config-dir")
            .arg(self.dir.join("config"))
            .arg("--cache-dir")
            .arg(&self.cache)
            .args(["--progress", "never"])
            .args(args);
        c
    }

    fn run_in_place(&self, args: &[&str]) -> Output {
        self.cmd_in_place(args).output().unwrap()
    }

    fn ok_json_in_place(&self, args: &[&str]) -> Value {
        let out = self.run_in_place(args);
        assert!(
            out.status.success(),
            "sift {:?} exit {:?}: {}\n{}",
            args,
            out.status.code(),
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        parse_one_json(&out.stdout)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn canonical_join(path: &Path, child: &str) -> String {
    fs::canonicalize(path)
        .unwrap()
        .join(child)
        .to_string_lossy()
        .into_owned()
}

fn parse_one_json(bytes: &[u8]) -> Value {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    let mut de = serde_json::Deserializer::from_str(&text);
    let value = Value::deserialize(&mut de).expect("stdout must be one JSON document");
    de.end().expect("no trailing non-whitespace on stdout");
    value
}

fn schema_path(command: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/schemas/v1")
        .join(format!("{}.schema.json", command.replace(' ', "-")))
}

fn load_schema(command: &str) -> Value {
    let path = schema_path(command);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap()
}

fn validate(value: &Value, schema: &Value, path: &str) {
    if let Some(c) = schema.get("const") {
        assert_eq!(value, c, "const mismatch at {path}");
    }
    if let Some(values) = schema.get("enum") {
        assert!(
            values.as_array().unwrap().contains(value),
            "{value} not in enum at {path}"
        );
    }
    if let Some(t) = schema.get("type") {
        let types: Vec<&str> = match t {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().map(|v| v.as_str().unwrap()).collect(),
            _ => panic!("bad type at {path}"),
        };
        let ok = types.iter().any(|ty| match *ty {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "boolean" => value.is_boolean(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64(),
            "null" => value.is_null(),
            other => panic!("unsupported schema type {other} at {path}"),
        });
        assert!(ok, "type {types:?} mismatch at {path}: {value}");
    }
    if let Some(min) = schema.get("minLength").and_then(Value::as_u64) {
        assert!(
            value.as_str().is_some_and(|s| s.len() as u64 >= min),
            "minLength at {path}"
        );
    }
    if let Some(obj) = value.as_object() {
        if let Some(required) = schema.get("required").and_then(Value::as_array) {
            for key in required {
                let key = key.as_str().unwrap();
                assert!(
                    obj.contains_key(key),
                    "missing required key {key} at {path}; object keys: {:?}",
                    obj.keys().collect::<Vec<_>>()
                );
            }
        }
        if let Some(props) = schema.get("properties").and_then(Value::as_object) {
            for (key, child_schema) in props {
                if let Some(child) = obj.get(key) {
                    validate(child, child_schema, &format!("{path}.{key}"));
                }
            }
        }
        if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
            let allowed: Vec<&str> = schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|p| p.keys().map(String::as_str).collect())
                .unwrap_or_default();
            for key in obj.keys() {
                assert!(
                    allowed.contains(&key.as_str()),
                    "unexpected key {key} at {path}"
                );
            }
        }
    }
    if let Some(arr) = value.as_array()
        && let Some(items) = schema.get("items")
    {
        for (i, item) in arr.iter().enumerate() {
            validate(item, items, &format!("{path}[{i}]"));
        }
    }
}

fn assert_schema(command: &str, value: &Value) {
    validate(value, &load_schema(command), command);
}

fn normalized(mut value: Value) -> Value {
    value["operation_id"] = Value::String("<operation_id>".into());
    value["cli_version"] = Value::String("<cli_version>".into());
    value
}

fn golden(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    normalized(serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap())
}

#[test]
fn status_envelope_matches_schema_and_golden() {
    let s = Sandbox::new("status");
    let v = s.ok_json(&["status", "--json"]);
    assert_schema("status", &v);
    assert_eq!(normalized(v), golden("status-empty.json"));
}

#[test]
fn dedup_plan_empty_matches_schema_and_golden() {
    let s = Sandbox::new("plan");
    let v = s.ok_json(&["dedup", "plan", "--json"]);
    assert_schema("dedup plan", &v);
    assert_eq!(normalized(v), golden("dedup-plan-empty.json"));
}

#[test]
fn review_list_empty_matches_schema_and_golden() {
    let s = Sandbox::new("review");
    s.ok_json(&["dedup", "plan", "--json"]);
    let v = s.ok_json(&["review", "list", "--json"]);
    assert_schema("review list", &v);
    assert_eq!(normalized(v), golden("review-list-empty.json"));
}

#[test]
fn json_stdout_is_single_document_with_progress_always() {
    let s = Sandbox::new("stdout");
    fs::write(s.root.join("a.jpg"), b"one").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--out")
        .arg(&s.out)
        .arg("--data-dir")
        .arg(&s.data)
        .arg("--cache-dir")
        .arg(&s.cache)
        .args(["--progress", "always", "--json", "scan"])
        .arg(s.root_arg())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{:?}: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let v = parse_one_json(&out.stdout);
    assert_schema("scan", &v);
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["files_found"], 1);
}

#[test]
fn report_errors_exit_partial_and_fatal_errors_exit_by_code() {
    // Partial report: changed source after scan.
    let s = Sandbox::new("partial");
    let src = s.root.join("IMG_20240707_160000.jpg");
    fs::write(&src, b"original").unwrap();
    s.ok_json(&["scan", &s.root_arg(), "--json"]);
    fs::write(&src, b"edited-after-scan").unwrap();
    let out = s.run(&["dates", "--apply", "--json"]);
    assert_eq!(out.status.code(), Some(3), "partial report exit code");
    let v = parse_one_json(&out.stdout);
    assert_schema("dates", &v);
    assert_eq!(v["ok"], false);
    assert_eq!(v["partial"], true);
    assert_eq!(v["errors"][0]["code"], "source_changed");
    assert_eq!(v["errors"][0]["retryable"], false);

    // Stale plan: fatal SourceChanged -> exit 4, still one JSON envelope.
    let s = Sandbox::new("stale");
    fs::write(s.root.join("a.jpg"), b"same").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(s.root.join("b.jpg"), b"same").unwrap();
    s.ok_json(&["scan", &s.root_arg(), "--json"]);
    s.ok_json(&["dedup", "plan", "--json"]);
    let plan_path = s.data.join("manifests").join("dedup.plan.json");
    let mut plan: Value = serde_json::from_str(&fs::read_to_string(&plan_path).unwrap()).unwrap();
    plan["digest"] = Value::String("edited".into());
    fs::write(&plan_path, serde_json::to_string_pretty(&plan).unwrap()).unwrap();
    let out = s.run(&["dedup", "apply", "--json"]);
    assert_eq!(out.status.code(), Some(4), "stale plan exit code");
    let v = parse_one_json(&out.stdout);
    assert_schema("dedup apply", &v);
    assert_eq!(v["ok"], false);
    assert_eq!(v["partial"], false);
    assert!(v["data"].is_null());
    assert_eq!(v["errors"][0]["code"], "source_changed");
    assert_eq!(v["errors"][0]["stage"], "fatal");
    assert!(v["errors"][0]["hint"].as_str().unwrap().contains("rescan"));

    // Usage error: exit 2, stderr usage, JSON error envelope when --json was requested.
    let out = s.run(&["--json", "--not-a-real-flag"]);
    assert_eq!(out.status.code(), Some(2), "usage exit code");
    let v = parse_one_json(&out.stdout);
    validate(&v, &load_schema("envelope"), "envelope");
    assert_eq!(v["ok"], false);
    assert_eq!(v["errors"][0]["code"], "invalid_input");
    assert!(!out.stderr.is_empty());
}

#[test]
fn color_control_colors_human_output_and_never_json() {
    let s = Sandbox::new("color");
    let colored = s.run(&["--color", "always", "status"]);
    assert!(colored.status.success());
    let text = String::from_utf8_lossy(&colored.stdout);
    assert!(text.contains("\x1b["), "expected ANSI colors: {text:?}");
    assert!(text.contains("sift status"), "{text}");

    let never = s.run(&["--color", "never", "status"]);
    assert!(never.status.success());
    assert!(
        !String::from_utf8_lossy(&never.stdout).contains("\x1b["),
        "--color never emitted ANSI"
    );

    let piped = s.run(&["status"]);
    assert!(piped.status.success());
    assert!(
        !String::from_utf8_lossy(&piped.stdout).contains("\x1b["),
        "piped auto output emitted ANSI"
    );

    let json = s.run(&["--color", "always", "status", "--json"]);
    assert!(json.status.success());
    assert!(
        !String::from_utf8_lossy(&json.stdout).contains("\x1b["),
        "--json emitted ANSI"
    );
    let value = parse_one_json(&json.stdout);
    assert_schema("status", &value);

    let error = s.run(&["--color", "always", "undo", "--op", "missing-op"]);
    assert!(!error.status.success());
    let stderr = String::from_utf8_lossy(&error.stderr);
    assert!(
        stderr.contains("\x1b["),
        "expected colored error: {stderr:?}"
    );
    assert!(stderr.contains("hint:"), "missing error hint: {stderr:?}");
}

#[test]
fn no_input_never_authorizes_apply() {
    let s = Sandbox::new("noinput");
    let a = s.root.join("a.jpg");
    let b = s.root.join("b.jpg");
    fs::write(&a, b"same").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(&b, b"same").unwrap();
    s.ok_json(&["scan", &s.root_arg(), "--json"]);
    s.ok_json(&["dedup", "plan", "--json"]);
    let v = s.ok_json(&["--no-input", "clean", "--json"]);
    assert_schema("clean", &v);
    assert_eq!(v["data"]["applied"], false);
    assert_eq!(v["data"]["moved"], 0);
    assert!(a.exists() && b.exists(), "no-input dry run must not mutate");
}

#[test]
fn command_schemas_validate_representative_outputs() {
    let s = Sandbox::new("schemas");
    fs::write(s.root.join("a.jpg"), b"same").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(s.root.join("b.jpg"), b"same").unwrap();

    let v = s.ok_json(&["status", "--json"]);
    assert_schema("status", &v);
    let v = s.ok_json(&["scan", &s.root_arg(), "--json"]);
    assert_schema("scan", &v);
    let v = s.ok_json(&["dedup", "plan", "--json"]);
    assert_schema("dedup plan", &v);
    let v = s.ok_json(&["review", "list", "--json"]);
    assert_schema("review list", &v);
    let v = s.ok_json(&["dates", "--json"]);
    assert_schema("dates", &v);
    let v = s.ok_json(&["clean", "--json"]);
    assert_schema("clean", &v);
    let v = s.ok_json(&["undo", "--json"]);
    assert_schema("undo", &v);
    let v = s.ok_json(&["audit", "--format", "csv", "--json"]);
    assert_schema("audit", &v);
    let v = s.ok_json(&["doctor", "--json"]);
    assert_schema("doctor", &v);
    let v = s.ok_json(&["run", &s.root_arg(), "--json"]);
    assert_schema("run", &v);
    let v = s.ok_json(&["sort", &s.root_arg(), "--json"]);
    assert_schema("sort", &v);
    let v = s.ok_json(&["dedup", "apply", "--json"]);
    assert_schema("dedup apply", &v);
}

#[test]
fn every_command_schema_exists_and_is_valid_json() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/schemas/v1");
    for f in fs::read_dir(&dir).unwrap() {
        let p = f.unwrap().path();
        let text = fs::read_to_string(&p).unwrap();
        let v: Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("invalid schema {}: {e}", p.display()));
        assert_eq!(v["$schema"], "https://json-schema.org/draft/2020-12/schema");
    }
    for cmd in [
        "status",
        "scan",
        "dedup plan",
        "dedup apply",
        "review list",
        "review update",
        "dates",
        "doctor",
        "audit",
        "run",
        "clean",
        "eval",
        "models fetch",
        "taxonomy init",
        "classify",
        "organize",
        "undo",
        "cluster",
        "embed",
    ] {
        let schema = load_schema(cmd);
        assert_eq!(schema["properties"]["command"]["const"], cmd);
    }
}

#[test]
fn documented_quickstart_runs_with_custom_dirs() {
    let s = Sandbox::new("quickstart");
    let a = s.root.join("a.jpg");
    let b = s.root.join("b.jpg");
    let dated = s.root.join("IMG_20240707_160000.jpg");
    fs::write(&a, b"same").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    fs::write(&b, b"same").unwrap();
    fs::write(&dated, b"dated").unwrap();

    let v = s.ok_json(&["scan", &s.root_arg(), "--json"]);
    assert_schema("scan", &v);
    let v = s.ok_json(&["dedup", "plan", "--json"]);
    assert_schema("dedup plan", &v);
    let v = s.ok_json(&["review", "list", "--json"]);
    assert_schema("review list", &v);
    let v = s.ok_json(&["clean", "--json"]);
    assert_schema("clean", &v);
    assert_eq!(v["data"]["applied"], false);
    let v = s.ok_json(&["dedup", "apply", "--apply", "--json"]);
    assert_schema("dedup apply", &v);
    assert_eq!(v["data"]["applied"], true);
    assert_eq!(v["data"]["placed"], 1);
    let v = s.ok_json(&["undo", "--json"]);
    assert_schema("undo", &v);
    assert!(a.exists() && b.exists() && dated.exists());
    let v = s.ok_json(&["dates", "--apply", "--json"]);
    assert_schema("dates", &v);
    assert!(v["data"]["placed"].as_u64().unwrap_or(0) >= 1);
    let v = s.ok_json(&["audit", "--format", "csv", "--json"]);
    assert_schema("audit", &v);
    let v = s.ok_json(&["undo", "--json"]);
    assert_schema("undo", &v);
    assert!(a.exists() && b.exists() && dated.exists());
}

#[test]
fn help_and_generated_artifacts_match_cli() {
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    for cmd in [
        "scan", "status", "dedup", "review", "doctor", "dates", "audit", "run", "sort", "clean",
        "eval", "undo",
    ] {
        assert!(help.contains(cmd), "help missing command {cmd}");
    }
    let docs_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-cli-and-config.md");
    let docs = fs::read_to_string(docs_path).unwrap();
    for cmd in [
        "sift scan",
        "sift status",
        "sift dedup plan",
        "sift review list",
        "sift doctor",
        "sift dates",
        "sift audit",
        "sift run",
        "sift sort",
        "sift clean",
        "sift eval",
        "sift undo",
    ] {
        assert!(docs.contains(cmd), "docs/07 missing `{cmd}`");
    }

    let generated = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/generated");
    for file in [
        "completions/sift.bash",
        "completions/sift.zsh",
        "completions/sift.fish",
        "completions/sift.ps1",
        "man/sift.1",
        "man/sift-dedup.1",
        "man/sift-dedup-plan.1",
    ] {
        let p = generated.join(file);
        let text = fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert!(!text.is_empty(), "{} is empty", p.display());
    }
    let bash = fs::read_to_string(generated.join("completions/sift.bash")).unwrap();
    assert!(bash.contains("dedup"));
    let man = fs::read_to_string(generated.join("man/sift.1")).unwrap();
    assert!(man.contains(".TH sift 1"));
}

#[test]
fn in_place_sort_rebuckets_in_place_and_undo_restores_originals() {
    let s = Sandbox::new("inplace");
    let a = s.root.join("IMG_20240101_011233.jpg");
    let b_dir = s.root.join("nested");
    fs::create_dir_all(&b_dir).unwrap();
    let b = b_dir.join("IMG_20240215_120000.jpg");
    fs::write(&a, b"one").unwrap();
    fs::write(&b, b"two").unwrap();

    let v = s.ok_json_in_place(&["sort", &s.root_arg(), "--json"]);
    assert_schema("sort", &v);
    assert_eq!(v["data"]["applied"], false);
    assert_eq!(v["data"]["out"], canonical_join(&s.root, "Sift"));
    assert_eq!(v["data"]["placed"], 0);
    assert!(
        !s.root.join("Sift").exists(),
        "dry-run must not create Sift"
    );

    let v = s.ok_json_in_place(&["sort", &s.root_arg(), "--apply", "--json"]);
    assert_eq!(v["data"]["placed"], 2);
    let week_a = s
        .root
        .join("Sift/Dates/2024-01/week-1/IMG_20240101_011233.jpg");
    let week_b = s
        .root
        .join("Sift/Dates/2024-02/week-3/IMG_20240215_120000.jpg");
    assert!(week_a.is_file() && week_b.is_file());
    assert!(!a.exists() && !b.exists());

    let v = s.ok_json_in_place(&["scan", &s.root_arg(), "--json"]);
    assert_eq!(v["data"]["files_found"], 0, "managed tree must be excluded");
    assert_eq!(v["data"]["pruned"], 0);

    let v = s.ok_json_in_place(&["sort", &s.root_arg(), "--apply", "--json"]);
    assert_eq!(v["data"]["placed"], 0);
    assert_eq!(v["data"]["already_sorted"], 2);

    let v = s.ok_json_in_place(&["dates", "--granularity", "month", "--apply", "--json"]);
    assert_schema("dates", &v);
    assert_eq!(v["data"]["rebucketed"], 2);
    let month_a = s.root.join("Sift/Dates/2024-01/IMG_20240101_011233.jpg");
    let month_b = s.root.join("Sift/Dates/2024-02/IMG_20240215_120000.jpg");
    assert!(month_a.is_file() && month_b.is_file());

    let v = s.ok_json_in_place(&["undo", "--json"]);
    assert_schema("undo", &v);
    assert_eq!(v["data"]["restored"], 4);
    assert!(
        a.is_file() && b.is_file(),
        "undo must restore original paths"
    );
    assert!(!month_a.exists() && !month_b.exists());
}

#[test]
fn in_place_unknown_sift_directory_conflicts_without_touching_media() {
    let s = Sandbox::new("siftcollision");
    let dir = s.root.join("Sift");
    fs::create_dir_all(&dir).unwrap();
    let user_file = dir.join("IMG_20240101_011233.jpg");
    fs::write(&user_file, b"user").unwrap();
    s.ok_json_in_place(&["scan", &s.root_arg(), "--json"]);
    let out = s.run_in_place(&["sort", &s.root_arg(), "--apply", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(4),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = parse_one_json(&out.stdout);
    assert_eq!(v["ok"], false);
    assert_eq!(v["errors"][0]["code"], "conflict");
    assert_eq!(fs::read(&user_file).unwrap(), b"user");
}

#[test]
fn multi_root_in_place_requires_root_selector_and_rejects_shared_run() {
    let s = Sandbox::new("multiroot");
    let r1 = s.root.join("a");
    let r2 = s.root.join("b");
    fs::create_dir_all(&r1).unwrap();
    fs::create_dir_all(&r2).unwrap();
    fs::write(r1.join("IMG_20240101_011233.jpg"), b"a").unwrap();
    fs::write(r2.join("IMG_20240202_011233.jpg"), b"b").unwrap();
    let r1s = r1.to_string_lossy().into_owned();
    let r2s = r2.to_string_lossy().into_owned();
    let v = s.ok_json_in_place(&["scan", &r1s, &r2s, "--json"]);
    assert_schema("scan", &v);

    let out = s.run_in_place(&["dates", "--json"]);
    assert_eq!(out.status.code(), Some(2));
    let v = parse_one_json(&out.stdout);
    assert_eq!(v["errors"][0]["code"], "invalid_input");

    let v = s.ok_json_in_place(&["dates", "--root", &r1s, "--json"]);
    assert_schema("dates", &v);
    assert_eq!(v["data"]["total_files"], 1);
    assert_eq!(v["data"]["out"], canonical_join(&r1, "Sift"));

    let out = s.run_in_place(&["sort", &r1s, &r2s, "--json"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn dates_plan_digest_is_bound_and_stale_plan_refused_without_mutation() {
    let s = Sandbox::new("datesplan");
    let a = s.root.join("IMG_20240101_011233.jpg");
    fs::write(&a, b"a").unwrap();
    s.ok_json_in_place(&["scan", &s.root_arg(), "--json"]);
    let v = s.ok_json_in_place(&["dates", "--json"]);
    let plan_path = v["data"]["plan_manifest"].as_str().unwrap().to_string();
    assert!(
        fs::read_to_string(&plan_path)
            .unwrap()
            .contains(&v["data"]["plan_digest"].as_str().unwrap().to_string())
    );

    let b = s.root.join("IMG_20240404_011233.jpg");
    fs::write(&b, b"b").unwrap();
    s.ok_json_in_place(&["scan", &s.root_arg(), "--json"]);
    let out = s.run_in_place(&["dates", "--plan", &plan_path, "--apply", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(4),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = parse_one_json(&out.stdout);
    assert_eq!(v["errors"][0]["code"], "source_changed");
    assert!(a.is_file() && b.is_file(), "stale plan must not move media");
    assert!(
        !s.root.join("Sift").exists(),
        "stale apply must not create managed tree"
    );

    let v = s.ok_json_in_place(&["dates", "--json"]);
    let plan_path = v["data"]["plan_manifest"].as_str().unwrap().to_string();
    let v = s.ok_json_in_place(&["dates", "--plan", &plan_path, "--apply", "--json"]);
    assert_eq!(v["data"]["placed"], 2);
}

#[test]
fn state_dir_alias_and_conflicting_flags_fail_closed() {
    let s = Sandbox::new("statedir");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--state-dir")
        .arg(&s.data)
        .arg("--config-dir")
        .arg(s.dir.join("config"))
        .arg("--cache-dir")
        .arg(&s.cache)
        .args(["--progress", "never", "status", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = parse_one_json(&out.stdout);
    assert_schema("status", &v);
    assert!(s.data.join("catalog.sqlite").is_file());

    let other = s.dir.join("other-state");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .arg("--state-dir")
        .arg(&s.data)
        .arg("--data-dir")
        .arg(&other)
        .args(["--progress", "never", "status", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let v = parse_one_json(&out.stdout);
    assert_eq!(v["errors"][0]["code"], "invalid_input");
    assert!(!other.exists());
}

#[cfg(feature = "semantic")]
#[test]
fn taxonomy_init_uses_config_dir_and_missing_taxonomy_has_hint() {
    let s = Sandbox::new("configtax");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .current_dir(&s.dir)
        .arg("--state-dir")
        .arg(&s.data)
        .arg("--config-dir")
        .arg(s.dir.join("config"))
        .arg("--cache-dir")
        .arg(&s.cache)
        .args(["--progress", "never", "taxonomy", "init", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(s.dir.join("config").join("taxonomy.toml").is_file());
    assert!(!s.dir.join("taxonomy.toml").exists(), "must not write cwd");
    assert!(
        !s.out.join("taxonomy.toml").exists(),
        "must not write media root"
    );

    let s2 = Sandbox::new("configtaxmissing");
    let out = Command::new(env!("CARGO_BIN_EXE_sift"))
        .current_dir(&s2.dir)
        .arg("--state-dir")
        .arg(&s2.data)
        .arg("--config-dir")
        .arg(s2.dir.join("config"))
        .arg("--cache-dir")
        .arg(&s2.cache)
        .args(["--progress", "never", "classify", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("sift taxonomy init"), "{text}");
}

#[test]
fn in_place_preserve_rebucket_keeps_relative_path_without_nesting_managed_tree() {
    let s = Sandbox::new("preserverebucket");
    let nested = s.root.join("nested");
    fs::create_dir_all(&nested).unwrap();
    let src = nested.join("IMG_20240505_140000.jpg");
    fs::write(&src, b"preserve").unwrap();
    let v = s.ok_json_in_place(&[
        "sort",
        &s.root_arg(),
        "--layout",
        "preserve",
        "--apply",
        "--json",
    ]);
    assert_eq!(v["data"]["placed"], 1);
    let week = s
        .root
        .join("Sift/Dates/2024-05/week-1/root/nested/IMG_20240505_140000.jpg");
    assert!(week.is_file(), "missing {}", week.display());
    let v = s.ok_json_in_place(&[
        "dates",
        "--granularity",
        "month",
        "--layout",
        "preserve",
        "--apply",
        "--json",
    ]);
    assert_eq!(v["data"]["rebucketed"], 1);
    let month = s
        .root
        .join("Sift/Dates/2024-05/root/nested/IMG_20240505_140000.jpg");
    assert!(month.is_file(), "missing {}", month.display());
    assert!(!week.exists());
}
