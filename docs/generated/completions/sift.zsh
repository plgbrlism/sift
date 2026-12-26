#compdef sift

autoload -U is-at-least

_sift() {
    typeset -A opt_args
    typeset -a _arguments_options
    local ret=1

    if is-at-least 5.2; then
        _arguments_options=(-s -S -C)
    else
        _arguments_options=(-s -C)
    fi

    local context curcontext="$curcontext" state line
    _arguments "${_arguments_options[@]}" : \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
'-V[Print version]' \
'--version[Print version]' \
":: :_sift_commands" \
"*::: :->sift" \
&& ret=0
    case $state in
    (sift)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-command-$line[1]:"
        case $line[1] in
            (scan)
_arguments "${_arguments_options[@]}" : \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
'*::roots:_files' \
&& ret=0
;;
(status)
_arguments "${_arguments_options[@]}" : \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(dedup)
_arguments "${_arguments_options[@]}" : \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
":: :_sift__subcmd__dedup_commands" \
"*::: :->dedup" \
&& ret=0

    case $state in
    (dedup)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-dedup-command-$line[1]:"
        case $line[1] in
            (plan)
_arguments "${_arguments_options[@]}" : \
'*--kinds=[comma or space separated\: exact, creation, resized, similar, video, all]:KINDS:_default' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
'--plan=[plan manifest; defaults to <data-dir>/manifests/dedup.plan.json]:PLAN:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--apply[actually move copies into staging]' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__dedup__subcmd__help_commands" \
"*::: :->help" \
&& ret=0

    case $state in
    (help)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-dedup-help-command-$line[1]:"
        case $line[1] in
            (plan)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
        esac
    ;;
esac
;;
(review)
_arguments "${_arguments_options[@]}" : \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
":: :_sift__subcmd__review_commands" \
"*::: :->review" \
&& ret=0

    case $state in
    (review)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-review-command-$line[1]:"
        case $line[1] in
            (list)
_arguments "${_arguments_options[@]}" : \
'--plan=[dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json]:PLAN:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(keep)
_arguments "${_arguments_options[@]}" : \
'--plan=[]:PLAN:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
'*::groups:_default' \
&& ret=0
;;
(remove)
_arguments "${_arguments_options[@]}" : \
'--plan=[]:PLAN:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
'*::groups:_default' \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__review__subcmd__help_commands" \
"*::: :->help" \
&& ret=0

    case $state in
    (help)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-review-help-command-$line[1]:"
        case $line[1] in
            (list)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(keep)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(remove)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
        esac
    ;;
esac
;;
(doctor)
_arguments "${_arguments_options[@]}" : \
'--model=[optional model id to check]:MODEL:_default' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(dates)
_arguments "${_arguments_options[@]}" : \
'--granularity=[group granularity]:GRANULARITY:(year month week)' \
'--layout=[destination layout under the date folder]:LAYOUT:((flat\:"place files directly in the date folder"
preserve\:"keep <source-folder>/<relative-path> below the date folder"))' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--apply[move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)]' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help (see more with '\''--help'\'')]' \
'--help[Print help (see more with '\''--help'\'')]' \
&& ret=0
;;
(audit)
_arguments "${_arguments_options[@]}" : \
'--format=[output format]:FORMAT:(csv html)' \
'--file=[output file; defaults to <data-dir>/manifests/audit.<csv|html>]:FILE:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(run)
_arguments "${_arguments_options[@]}" : \
'--layout=[destination layout under the date folder]:LAYOUT:((flat\:"place files directly in the date folder"
preserve\:"keep <source-folder>/<relative-path> below the date folder"))' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--apply[move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)]' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help (see more with '\''--help'\'')]' \
'--help[Print help (see more with '\''--help'\'')]' \
'*::roots:_files' \
&& ret=0
;;
(clean)
_arguments "${_arguments_options[@]}" : \
'--plan=[dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json]:PLAN:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--apply[actually move duplicate copies to trash]' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(eval)
_arguments "${_arguments_options[@]}" : \
'--set=[directory with media files and labels.json]:SET:_files' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(undo)
_arguments "${_arguments_options[@]}" : \
'--op=[only undo journal entries for this operation id (list ids with \`sift audit --format csv\`)]:OP:_default' \
'--out=[media output root only, for dated moves (default\: platform Pictures/Sift)]:OUT:_files' \
'--data-dir=[state directory for catalog, manifests, journal, doctor (default\: platform data dir)]:DATA_DIR:_files' \
'--cache-dir=[cache directory for frames and indices (default\: platform cache dir)]:CACHE_DIR:_files' \
'--catalog=[catalog sqlite path (overrides <data-dir>/catalog.sqlite)]:CATALOG:_files' \
'--jobs=[worker threads]:JOBS:_default' \
'--model-dir=[local model directory (default\: <cache-dir>/models)]:MODEL_DIR:_files' \
'--progress=[progress display on stderr (stdout json stays clean)]:PROGRESS:(auto always never)' \
'--color=[colorize human output (never affects --json)]:COLOR:(auto always never)' \
'--dry-run[preview without changing files or journal]' \
'--json[machine-readable json on stdout]' \
'--no-input[never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__help_commands" \
"*::: :->help" \
&& ret=0

    case $state in
    (help)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-help-command-$line[1]:"
        case $line[1] in
            (scan)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(status)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(dedup)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__help__subcmd__dedup_commands" \
"*::: :->dedup" \
&& ret=0

    case $state in
    (dedup)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-help-dedup-command-$line[1]:"
        case $line[1] in
            (plan)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
(review)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__help__subcmd__review_commands" \
"*::: :->review" \
&& ret=0

    case $state in
    (review)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-help-review-command-$line[1]:"
        case $line[1] in
            (list)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(keep)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(remove)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
(doctor)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(dates)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(audit)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(run)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(clean)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(eval)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(undo)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
        esac
    ;;
esac
}

(( $+functions[_sift_commands] )) ||
_sift_commands() {
    local commands; commands=(
'scan:walk roots and index media metadata + content hashes' \
'status:show catalog counts' \
'dedup:deduplication commands' \
'review:review duplicate decisions without a browser page' \
'doctor:write a support diagnostics bundle and print environment/root/model checks' \
'dates:move media into dated folders; dry-run unless --apply; default month' \
'audit:export audit report (CSV or HTML) from journal and manifests' \
'run:one-command workflow\: scan, dedup plan, month date sort (dry-run unless --apply)' \
'clean:move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)' \
'eval:measure dedup false-positive and miss rates against a labeled set' \
'undo:undo journaled moves/removals; all history by default, or one op_id' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift commands' commands "$@"
}
(( $+functions[_sift__subcmd__audit_commands] )) ||
_sift__subcmd__audit_commands() {
    local commands; commands=()
    _describe -t commands 'sift audit commands' commands "$@"
}
(( $+functions[_sift__subcmd__clean_commands] )) ||
_sift__subcmd__clean_commands() {
    local commands; commands=()
    _describe -t commands 'sift clean commands' commands "$@"
}
(( $+functions[_sift__subcmd__dates_commands] )) ||
_sift__subcmd__dates_commands() {
    local commands; commands=()
    _describe -t commands 'sift dates commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup_commands] )) ||
_sift__subcmd__dedup_commands() {
    local commands; commands=(
'plan:compute duplicate groups and write a json plan; no files change' \
'apply:move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift dedup commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__apply_commands] )) ||
_sift__subcmd__dedup__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift dedup apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__help_commands] )) ||
_sift__subcmd__dedup__subcmd__help_commands() {
    local commands; commands=(
'plan:compute duplicate groups and write a json plan; no files change' \
'apply:move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift dedup help commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__help__subcmd__apply_commands] )) ||
_sift__subcmd__dedup__subcmd__help__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift dedup help apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__dedup__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift dedup help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__help__subcmd__plan_commands] )) ||
_sift__subcmd__dedup__subcmd__help__subcmd__plan_commands() {
    local commands; commands=()
    _describe -t commands 'sift dedup help plan commands' commands "$@"
}
(( $+functions[_sift__subcmd__dedup__subcmd__plan_commands] )) ||
_sift__subcmd__dedup__subcmd__plan_commands() {
    local commands; commands=()
    _describe -t commands 'sift dedup plan commands' commands "$@"
}
(( $+functions[_sift__subcmd__doctor_commands] )) ||
_sift__subcmd__doctor_commands() {
    local commands; commands=()
    _describe -t commands 'sift doctor commands' commands "$@"
}
(( $+functions[_sift__subcmd__eval_commands] )) ||
_sift__subcmd__eval_commands() {
    local commands; commands=()
    _describe -t commands 'sift eval commands' commands "$@"
}
(( $+functions[_sift__subcmd__help_commands] )) ||
_sift__subcmd__help_commands() {
    local commands; commands=(
'scan:walk roots and index media metadata + content hashes' \
'status:show catalog counts' \
'dedup:deduplication commands' \
'review:review duplicate decisions without a browser page' \
'doctor:write a support diagnostics bundle and print environment/root/model checks' \
'dates:move media into dated folders; dry-run unless --apply; default month' \
'audit:export audit report (CSV or HTML) from journal and manifests' \
'run:one-command workflow\: scan, dedup plan, month date sort (dry-run unless --apply)' \
'clean:move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)' \
'eval:measure dedup false-positive and miss rates against a labeled set' \
'undo:undo journaled moves/removals; all history by default, or one op_id' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift help commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__audit_commands] )) ||
_sift__subcmd__help__subcmd__audit_commands() {
    local commands; commands=()
    _describe -t commands 'sift help audit commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__clean_commands] )) ||
_sift__subcmd__help__subcmd__clean_commands() {
    local commands; commands=()
    _describe -t commands 'sift help clean commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__dates_commands] )) ||
_sift__subcmd__help__subcmd__dates_commands() {
    local commands; commands=()
    _describe -t commands 'sift help dates commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__dedup_commands] )) ||
_sift__subcmd__help__subcmd__dedup_commands() {
    local commands; commands=(
'plan:compute duplicate groups and write a json plan; no files change' \
'apply:move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply' \
    )
    _describe -t commands 'sift help dedup commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__dedup__subcmd__apply_commands] )) ||
_sift__subcmd__help__subcmd__dedup__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift help dedup apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__dedup__subcmd__plan_commands] )) ||
_sift__subcmd__help__subcmd__dedup__subcmd__plan_commands() {
    local commands; commands=()
    _describe -t commands 'sift help dedup plan commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__doctor_commands] )) ||
_sift__subcmd__help__subcmd__doctor_commands() {
    local commands; commands=()
    _describe -t commands 'sift help doctor commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__eval_commands] )) ||
_sift__subcmd__help__subcmd__eval_commands() {
    local commands; commands=()
    _describe -t commands 'sift help eval commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__review_commands] )) ||
_sift__subcmd__help__subcmd__review_commands() {
    local commands; commands=(
'list:list duplicate groups and current decisions' \
'keep:keep all copies in the selected groups' \
'remove:remove all copies in the selected groups' \
    )
    _describe -t commands 'sift help review commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__review__subcmd__keep_commands] )) ||
_sift__subcmd__help__subcmd__review__subcmd__keep_commands() {
    local commands; commands=()
    _describe -t commands 'sift help review keep commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__review__subcmd__list_commands] )) ||
_sift__subcmd__help__subcmd__review__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift help review list commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__review__subcmd__remove_commands] )) ||
_sift__subcmd__help__subcmd__review__subcmd__remove_commands() {
    local commands; commands=()
    _describe -t commands 'sift help review remove commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__run_commands] )) ||
_sift__subcmd__help__subcmd__run_commands() {
    local commands; commands=()
    _describe -t commands 'sift help run commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__scan_commands] )) ||
_sift__subcmd__help__subcmd__scan_commands() {
    local commands; commands=()
    _describe -t commands 'sift help scan commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__status_commands] )) ||
_sift__subcmd__help__subcmd__status_commands() {
    local commands; commands=()
    _describe -t commands 'sift help status commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__undo_commands] )) ||
_sift__subcmd__help__subcmd__undo_commands() {
    local commands; commands=()
    _describe -t commands 'sift help undo commands' commands "$@"
}
(( $+functions[_sift__subcmd__review_commands] )) ||
_sift__subcmd__review_commands() {
    local commands; commands=(
'list:list duplicate groups and current decisions' \
'keep:keep all copies in the selected groups' \
'remove:remove all copies in the selected groups' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift review commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__help_commands] )) ||
_sift__subcmd__review__subcmd__help_commands() {
    local commands; commands=(
'list:list duplicate groups and current decisions' \
'keep:keep all copies in the selected groups' \
'remove:remove all copies in the selected groups' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift review help commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__review__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift review help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__help__subcmd__keep_commands] )) ||
_sift__subcmd__review__subcmd__help__subcmd__keep_commands() {
    local commands; commands=()
    _describe -t commands 'sift review help keep commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__help__subcmd__list_commands] )) ||
_sift__subcmd__review__subcmd__help__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift review help list commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__help__subcmd__remove_commands] )) ||
_sift__subcmd__review__subcmd__help__subcmd__remove_commands() {
    local commands; commands=()
    _describe -t commands 'sift review help remove commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__keep_commands] )) ||
_sift__subcmd__review__subcmd__keep_commands() {
    local commands; commands=()
    _describe -t commands 'sift review keep commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__list_commands] )) ||
_sift__subcmd__review__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift review list commands' commands "$@"
}
(( $+functions[_sift__subcmd__review__subcmd__remove_commands] )) ||
_sift__subcmd__review__subcmd__remove_commands() {
    local commands; commands=()
    _describe -t commands 'sift review remove commands' commands "$@"
}
(( $+functions[_sift__subcmd__run_commands] )) ||
_sift__subcmd__run_commands() {
    local commands; commands=()
    _describe -t commands 'sift run commands' commands "$@"
}
(( $+functions[_sift__subcmd__scan_commands] )) ||
_sift__subcmd__scan_commands() {
    local commands; commands=()
    _describe -t commands 'sift scan commands' commands "$@"
}
(( $+functions[_sift__subcmd__status_commands] )) ||
_sift__subcmd__status_commands() {
    local commands; commands=()
    _describe -t commands 'sift status commands' commands "$@"
}
(( $+functions[_sift__subcmd__undo_commands] )) ||
_sift__subcmd__undo_commands() {
    local commands; commands=()
    _describe -t commands 'sift undo commands' commands "$@"
}

if [ "$funcstack[1]" = "_sift" ]; then
    _sift "$@"
else
    compdef _sift sift
fi
