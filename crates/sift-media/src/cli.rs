use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliProgressMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliColor {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliGranularity {
    Year,
    Month,
    Week,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliLayout {
    /// place files directly in the date folder
    Flat,
    /// keep <source-folder>/<relative-path> below the date folder
    Preserve,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliAuditFormat {
    Csv,
    Html,
}

#[derive(Parser, Debug)]
#[command(
    name = "sift",
    version,
    about = "Local zero-token photo and video sorter"
)]
pub struct Cli {
    /// explicit media output root; default sorts in place under <root>/Sift
    #[arg(long, global = true, env = "SIFT_OUT")]
    pub out: Option<PathBuf>,

    /// library root selector when the catalog has multiple roots
    #[arg(long, global = true)]
    pub root: Option<PathBuf>,

    /// config directory for taxonomy.toml (default: platform config dir)
    #[arg(long, global = true, env = "SIFT_CONFIG_DIR")]
    pub config_dir: Option<PathBuf>,

    /// state directory for catalog, manifests, journal, doctor (default: platform state dir)
    #[arg(long, global = true, env = "SIFT_STATE_DIR")]
    pub state_dir: Option<PathBuf>,

    /// compatibility alias for --state-dir (default: platform state dir)
    #[arg(long, global = true, env = "SIFT_DATA_DIR")]
    pub data_dir: Option<PathBuf>,

    /// cache directory for frames and indices (default: platform cache dir)
    #[arg(long, global = true, env = "SIFT_CACHE_DIR")]
    pub cache_dir: Option<PathBuf>,

    /// catalog sqlite path (overrides <data-dir>/catalog.sqlite)
    #[arg(long, global = true)]
    pub catalog: Option<PathBuf>,

    /// machine-readable json on stdout
    #[arg(long, global = true)]
    pub json: bool,

    /// never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)
    #[arg(long, global = true)]
    pub no_input: bool,

    /// worker threads
    #[arg(long, global = true)]
    pub jobs: Option<usize>,

    /// local model directory (default: <cache-dir>/models)
    #[arg(long, global = true, env = "SIFT_MODEL_DIR")]
    pub model_dir: Option<PathBuf>,

    /// progress display on stderr (stdout json stays clean)
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub progress: CliProgressMode,

    /// colorize human output (never affects --json)
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub color: CliColor,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// walk roots and index media metadata + content hashes
    Scan {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
    },
    /// show catalog counts
    Status,
    /// deduplication commands
    Dedup {
        #[command(subcommand)]
        command: DedupCommand,
    },
    /// review duplicate decisions without a browser page
    Review {
        #[command(subcommand)]
        command: ReviewCommand,
    },
    /// write a support diagnostics bundle and print environment/root/model checks
    Doctor {
        /// optional model id to check
        #[arg(long)]
        model: Option<String>,
    },
    /// move media into dated folders; dry-run unless --apply; default week
    Dates {
        /// group granularity
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        /// destination layout under the date folder
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        /// apply a reviewed dates plan; fails if the plan is stale
        #[arg(long)]
        plan: Option<PathBuf>,
        /// move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)
        #[arg(long)]
        apply: bool,
    },
    /// export audit report (CSV or HTML) from journal and manifests
    Audit {
        /// output format
        #[arg(long, value_enum, default_value = "html")]
        format: CliAuditFormat,
        /// output file; defaults to <data-dir>/manifests/audit.<csv|html>
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// one-command workflow: scan, dedup plan, date sort (dry-run unless --apply)
    Run {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
        /// group granularity
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        /// destination layout under the date folder
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        /// move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)
        #[arg(long)]
        apply: bool,
    },
    /// primary workflow alias for run: scan, exact dedup plan, date sort
    Sort {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
        /// group granularity
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        /// destination layout under the date folder
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        /// move files into the managed date tree; dry-run by default
        #[arg(long)]
        apply: bool,
    },
    /// move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)
    Clean {
        /// dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
        /// actually move duplicate copies to trash
        #[arg(long)]
        apply: bool,
    },
    /// measure dedup false-positive and miss rates against a labeled set
    Eval {
        /// directory with media files and labels.json
        #[arg(long)]
        set: PathBuf,
    },
    #[cfg(feature = "semantic")]
    /// experimental: local model files management (network only on fetch)
    Models {
        #[command(subcommand)]
        command: ModelsCommand,
    },
    #[cfg(feature = "semantic")]
    /// experimental: taxonomy config helpers
    Taxonomy {
        #[command(subcommand)]
        command: TaxonomyCommand,
    },
    #[cfg(feature = "semantic")]
    /// experimental: classify embedded media against a taxonomy using prompts/examples
    Classify {
        #[arg(long)]
        taxonomy: Option<PathBuf>,
        #[arg(long)]
        model: Option<String>,
    },
    #[cfg(feature = "semantic")]
    /// experimental: copy classified media into Tags/<category>/ and Tags/Unknown/
    Organize {
        #[arg(long)]
        taxonomy: Option<PathBuf>,
        #[arg(long)]
        model: Option<String>,
        /// actually create files and journal entries; default is dry-run plan
        #[arg(long)]
        apply: bool,
    },
    /// undo journaled moves/removals; all history by default, or one op_id
    Undo {
        /// only undo journal entries for this operation id (list ids with `sift audit --format csv`)
        #[arg(long)]
        op: Option<String>,
        /// preview without changing files or journal
        #[arg(long)]
        dry_run: bool,
    },
    #[cfg(feature = "semantic")]
    /// experimental: build HNSW index and mutual-neighbor visual clusters
    Cluster {
        #[arg(long)]
        model: Option<String>,
        /// minimum cosine similarity for a neighbor edge
        #[arg(long, default_value_t = 0.80)]
        threshold: f32,
        /// nearest neighbors per vector
        #[arg(long, default_value_t = 10)]
        k: usize,
    },
    #[cfg(feature = "semantic")]
    /// experimental: embed pending images/videos (keyframes) with local vision model; resumable, checkpointed
    Embed {
        #[arg(long)]
        model: Option<String>,
        /// max images this run (useful for samples)
        #[arg(long)]
        limit: Option<usize>,
        #[arg(long, default_value_t = 8)]
        batch_size: usize,
    },
}

#[cfg(feature = "semantic")]
#[derive(Subcommand, Debug)]
pub enum TaxonomyCommand {
    /// write a starter taxonomy.toml
    Init {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
}

#[cfg(feature = "semantic")]
#[derive(Subcommand, Debug)]
pub enum ModelsCommand {
    /// download/verify model files into the local model dir
    Fetch {
        #[arg(long)]
        model: Option<String>,
    },
}

#[derive(Subcommand, Debug)]
pub enum ReviewCommand {
    /// list duplicate groups and current decisions
    List {
        /// dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
    },
    /// keep all copies in the selected groups
    Keep {
        #[arg(required = true)]
        groups: Vec<String>,
        #[arg(long)]
        plan: Option<PathBuf>,
    },
    /// remove all copies in the selected groups
    Remove {
        #[arg(required = true)]
        groups: Vec<String>,
        #[arg(long)]
        plan: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
pub enum DedupCommand {
    /// compute duplicate groups and write a json plan; no files change
    Plan {
        /// comma or space separated: exact, creation, resized, similar, video, all
        #[arg(long, value_delimiter = ',', num_args = 1..,
              default_values_t = ["exact".to_string()])]
        kinds: Vec<String>,
    },
    /// move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply
    Apply {
        /// plan manifest; defaults to <data-dir>/manifests/dedup.plan.json
        #[arg(long)]
        plan: Option<PathBuf>,
        /// actually move copies into staging
        #[arg(long)]
        apply: bool,
    },
}
