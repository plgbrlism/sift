# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_sift_global_optspecs
    string join \n out= root= config-dir= state-dir= data-dir= cache-dir= catalog= json no-input jobs= model-dir= progress= color= h/help V/version
end

function __fish_sift_needs_command
    # Figure out if the current invocation already has a command.
    set -l cmd (commandline -opc)
    set -e cmd[1]
    argparse -s (__fish_sift_global_optspecs) -- $cmd 2>/dev/null
    or return
    if set -q argv[1]
        # Also print the command, so this can be used to figure out what it is.
        echo $argv[1]
        return 1
    end
    return 0
end

function __fish_sift_using_subcommand
    set -l cmd (__fish_sift_needs_command)
    test -z "$cmd"
    and return 1
    contains -- $cmd[1] $argv
end

complete -c sift -n "__fish_sift_needs_command" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_needs_command" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_needs_command" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_needs_command" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_needs_command" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_needs_command" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_needs_command" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_needs_command" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_needs_command" -s V -l version -d 'Print version'
complete -c sift -n "__fish_sift_needs_command" -f -a "scan" -d 'walk roots and index media metadata + content hashes'
complete -c sift -n "__fish_sift_needs_command" -f -a "status" -d 'show catalog counts'
complete -c sift -n "__fish_sift_needs_command" -f -a "dedup" -d 'deduplication commands'
complete -c sift -n "__fish_sift_needs_command" -f -a "review" -d 'review duplicate decisions without a browser page'
complete -c sift -n "__fish_sift_needs_command" -f -a "doctor" -d 'write a support diagnostics bundle and print environment/root/model checks'
complete -c sift -n "__fish_sift_needs_command" -f -a "dates" -d 'move media into dated folders; dry-run unless --apply; default week'
complete -c sift -n "__fish_sift_needs_command" -f -a "audit" -d 'export audit report (CSV or HTML) from journal and manifests'
complete -c sift -n "__fish_sift_needs_command" -f -a "run" -d 'one-command workflow: scan, dedup plan, date sort (dry-run unless --apply)'
complete -c sift -n "__fish_sift_needs_command" -f -a "sort" -d 'primary workflow alias for run: scan, exact dedup plan, date sort'
complete -c sift -n "__fish_sift_needs_command" -f -a "clean" -d 'move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)'
complete -c sift -n "__fish_sift_needs_command" -f -a "eval" -d 'measure dedup false-positive and miss rates against a labeled set'
complete -c sift -n "__fish_sift_needs_command" -f -a "undo" -d 'undo journaled moves/removals; all history by default, or one op_id'
complete -c sift -n "__fish_sift_needs_command" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand scan" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand scan" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand scan" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand scan" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand scan" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand scan" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand status" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand status" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand status" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand status" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand status" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand status" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand status" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -f -a "plan" -d 'compute duplicate groups and write a json plan; no files change'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -f -a "apply" -d 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply'
complete -c sift -n "__fish_sift_using_subcommand dedup; and not __fish_seen_subcommand_from plan apply help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l kinds -d 'comma or space separated: exact, creation, resized, similar, video, all' -r
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from plan" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l plan -d 'plan manifest; defaults to <data-dir>/manifests/dedup.plan.json' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l apply -d 'actually move copies into staging'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from apply" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from help" -f -a "plan" -d 'compute duplicate groups and write a json plan; no files change'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from help" -f -a "apply" -d 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply'
complete -c sift -n "__fish_sift_using_subcommand dedup; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -f -a "list" -d 'list duplicate groups and current decisions'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -f -a "keep" -d 'keep all copies in the selected groups'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -f -a "remove" -d 'remove all copies in the selected groups'
complete -c sift -n "__fish_sift_using_subcommand review; and not __fish_seen_subcommand_from list keep remove help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l plan -d 'dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l plan -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from keep" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l plan -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from remove" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from help" -f -a "list" -d 'list duplicate groups and current decisions'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from help" -f -a "keep" -d 'keep all copies in the selected groups'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from help" -f -a "remove" -d 'remove all copies in the selected groups'
complete -c sift -n "__fish_sift_using_subcommand review; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand doctor" -l model -d 'optional model id to check' -r
complete -c sift -n "__fish_sift_using_subcommand doctor" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand doctor" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand doctor" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand doctor" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand doctor" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand doctor" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand doctor" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dates" -l granularity -d 'group granularity' -r -f -a "year\t''
month\t''
week\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l layout -d 'destination layout under the date folder' -r -f -a "flat\t'place files directly in the date folder'
preserve\t'keep <source-folder>/<relative-path> below the date folder'"
complete -c sift -n "__fish_sift_using_subcommand dates" -l plan -d 'apply a reviewed dates plan; fails if the plan is stale' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand dates" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l apply -d 'move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)'
complete -c sift -n "__fish_sift_using_subcommand dates" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand dates" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand dates" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c sift -n "__fish_sift_using_subcommand audit" -l format -d 'output format' -r -f -a "csv\t''
html\t''"
complete -c sift -n "__fish_sift_using_subcommand audit" -l file -d 'output file; defaults to <data-dir>/manifests/audit.<csv|html>' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand audit" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand audit" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand audit" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand audit" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand audit" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand audit" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand run" -l granularity -d 'group granularity' -r -f -a "year\t''
month\t''
week\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l layout -d 'destination layout under the date folder' -r -f -a "flat\t'place files directly in the date folder'
preserve\t'keep <source-folder>/<relative-path> below the date folder'"
complete -c sift -n "__fish_sift_using_subcommand run" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand run" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l apply -d 'move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)'
complete -c sift -n "__fish_sift_using_subcommand run" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand run" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand run" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c sift -n "__fish_sift_using_subcommand sort" -l granularity -d 'group granularity' -r -f -a "year\t''
month\t''
week\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l layout -d 'destination layout under the date folder' -r -f -a "flat\t'place files directly in the date folder'
preserve\t'keep <source-folder>/<relative-path> below the date folder'"
complete -c sift -n "__fish_sift_using_subcommand sort" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand sort" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l apply -d 'move files into the managed date tree; dry-run by default'
complete -c sift -n "__fish_sift_using_subcommand sort" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand sort" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand sort" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c sift -n "__fish_sift_using_subcommand clean" -l plan -d 'dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand clean" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand clean" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand clean" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand clean" -l apply -d 'actually move duplicate copies to trash'
complete -c sift -n "__fish_sift_using_subcommand clean" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand clean" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand clean" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand eval" -l set -d 'directory with media files and labels.json' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand eval" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand eval" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand eval" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand eval" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand eval" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand eval" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand undo" -l op -d 'only undo journal entries for this operation id (list ids with `sift audit --format csv`)' -r
complete -c sift -n "__fish_sift_using_subcommand undo" -l out -d 'explicit media output root; default sorts in place under <root>/Sift' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l root -d 'library root selector when the catalog has multiple roots' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l config-dir -d 'config directory for taxonomy.toml (default: platform config dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l state-dir -d 'state directory for catalog, manifests, journal, doctor (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l data-dir -d 'compatibility alias for --state-dir (default: platform state dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l cache-dir -d 'cache directory for frames and indices (default: platform cache dir)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l catalog -d 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l jobs -d 'worker threads' -r
complete -c sift -n "__fish_sift_using_subcommand undo" -l model-dir -d 'local model directory (default: <cache-dir>/models)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l progress -d 'progress display on stderr (stdout json stays clean)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand undo" -l color -d 'colorize human output (never affects --json)' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand undo" -l dry-run -d 'preview without changing files or journal'
complete -c sift -n "__fish_sift_using_subcommand undo" -l json -d 'machine-readable json on stdout'
complete -c sift -n "__fish_sift_using_subcommand undo" -l no-input -d 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)'
complete -c sift -n "__fish_sift_using_subcommand undo" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "scan" -d 'walk roots and index media metadata + content hashes'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "status" -d 'show catalog counts'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "dedup" -d 'deduplication commands'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "review" -d 'review duplicate decisions without a browser page'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "doctor" -d 'write a support diagnostics bundle and print environment/root/model checks'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "dates" -d 'move media into dated folders; dry-run unless --apply; default week'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "audit" -d 'export audit report (CSV or HTML) from journal and manifests'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "run" -d 'one-command workflow: scan, dedup plan, date sort (dry-run unless --apply)'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "sort" -d 'primary workflow alias for run: scan, exact dedup plan, date sort'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "clean" -d 'move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "eval" -d 'measure dedup false-positive and miss rates against a labeled set'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "undo" -d 'undo journaled moves/removals; all history by default, or one op_id'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from scan status dedup review doctor dates audit run sort clean eval undo help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from dedup" -f -a "plan" -d 'compute duplicate groups and write a json plan; no files change'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from dedup" -f -a "apply" -d 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from review" -f -a "list" -d 'list duplicate groups and current decisions'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from review" -f -a "keep" -d 'keep all copies in the selected groups'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from review" -f -a "remove" -d 'remove all copies in the selected groups'
