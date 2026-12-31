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
    SmartDays,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliLayout {
    Flat,
    Preserve,
}

#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum CliDateSource {
    Modified,
    Created,
}

#[derive(Parser, Debug)]
#[command(name = "sift", version, about = "Local photo and video library sorter")]
pub struct Cli {
    /// one library root; SIFT_LIBRARY is also accepted
    #[arg(long, global = true, env = "SIFT_LIBRARY")]
    pub library: Option<PathBuf>,

    /// short-lived alias for --library
    #[arg(long, global = true)]
    pub root: Option<PathBuf>,

    /// one JSON envelope on stdout
    #[arg(long, global = true)]
    pub json: bool,

    /// never read stdin; never authorizes mutation
    #[arg(long, global = true)]
    pub no_input: bool,

    /// disposable cache directory (never library state)
    #[arg(long, global = true, env = "SIFT_CACHE_DIR")]
    pub cache_dir: Option<PathBuf>,

    /// progress display on stderr
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub progress: CliProgressMode,

    /// colorize human output
    #[arg(long, global = true, value_enum, default_value = "auto")]
    pub color: CliColor,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// root-local library state commands
    Library {
        #[command(subcommand)]
        command: LibraryCommand,
    },
    /// sealed plan commands
    Plan {
        #[command(subcommand)]
        command: PlanCommand,
    },
    /// update the derived catalog cache; advances revision only on file changes
    Scan,
    /// list operation history from the shared library journal
    History {
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// prepare or apply an undo plan for one operation
    Undo {
        #[arg(long)]
        op: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
    /// create or apply a calendar date plan
    Dates {
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        #[arg(long)]
        day_name: Vec<String>,
        #[arg(long)]
        plan: Option<String>,
        #[arg(long)]
        apply: bool,
    },
    /// create and optionally apply a calendar date plan for one library
    Sort {
        root: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        #[arg(long)]
        day_name: Vec<String>,
        #[arg(long)]
        apply: bool,
    },
    /// interactive One by one session (terminal only)
    OneByOne {
        #[arg(long)]
        include_sorted: bool,
        #[arg(long)]
        target: Vec<String>,
    },
    /// compatibility alias for one-library sort
    Run {
        root: Option<PathBuf>,
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        #[arg(long)]
        day_name: Vec<String>,
        #[arg(long)]
        apply: bool,
    },
}

#[derive(Subcommand, Debug)]
pub enum LibraryCommand {
    /// create Sift/.sift state without scanning or moving media
    Init {
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "UTC")]
        time_zone: String,
    },
    Info,
    Validate,
    SetTimeZone {
        zone: String,
    },
}

#[derive(Subcommand, Debug)]
pub enum PlanCommand {
    /// create and seal a plan; never moves media
    Create {
        #[arg(long, default_value = "date")]
        mode: String,
        #[arg(long, value_enum, default_value = "week")]
        granularity: CliGranularity,
        #[arg(long, value_enum, default_value = "flat")]
        layout: CliLayout,
        #[arg(long)]
        day_name: Vec<String>,
        #[arg(long, default_value_t = 6)]
        gap_hours: u32,
        #[arg(long, default_value_t = 10)]
        min_files: usize,
        #[arg(long, value_enum, default_value = "modified")]
        date_source: CliDateSource,
    },
    List,
    Show {
        plan: String,
    },
    Items {
        plan: String,
        #[arg(long)]
        group: Option<String>,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        cursor: usize,
    },
    Edit {
        plan: String,
        #[arg(long)]
        exclude: Vec<String>,
        #[arg(long)]
        include: Vec<String>,
        #[arg(long)]
        skip_group: Vec<String>,
        #[arg(long)]
        unskip_group: Vec<String>,
        #[arg(long, num_args = 2, value_names = ["GROUP_ID", "NAME"])]
        rename_group: Vec<String>,
        #[arg(long, num_args = 1..)]
        merge_groups: Vec<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        split_group: Vec<String>,
        #[arg(long, num_args = 2, value_names = ["DATE", "NAME"], action = clap::ArgAction::Append)]
        day_name: Vec<String>,
        #[arg(long)]
        clear_day_name: Vec<String>,
    },
    Apply {
        plan: String,
    },
    Discard {
        plan: String,
    },
}
