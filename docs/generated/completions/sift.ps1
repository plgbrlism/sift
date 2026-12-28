
using namespace System.Management.Automation
using namespace System.Management.Automation.Language

Register-ArgumentCompleter -Native -CommandName 'sift' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'sift'
        for ($i = 1; $i -lt $commandElements.Count; $i++) {
            $element = $commandElements[$i]
            if ($element -isnot [StringConstantExpressionAst] -or
                $element.StringConstantType -ne [StringConstantType]::BareWord -or
                $element.Value.StartsWith('-') -or
                $element.Value -eq $wordToComplete) {
                break
        }
        $element.Value
    }) -join ';'

    $completions = @(switch ($command) {
        'sift' {
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('-V', '-V ', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('scan', 'scan', [CompletionResultType]::ParameterValue, 'walk roots and index media metadata + content hashes')
            [CompletionResult]::new('status', 'status', [CompletionResultType]::ParameterValue, 'show catalog counts')
            [CompletionResult]::new('dedup', 'dedup', [CompletionResultType]::ParameterValue, 'deduplication commands')
            [CompletionResult]::new('review', 'review', [CompletionResultType]::ParameterValue, 'review duplicate decisions without a browser page')
            [CompletionResult]::new('doctor', 'doctor', [CompletionResultType]::ParameterValue, 'write a support diagnostics bundle and print environment/root/model checks')
            [CompletionResult]::new('dates', 'dates', [CompletionResultType]::ParameterValue, 'move media into dated folders; dry-run unless --apply; default week')
            [CompletionResult]::new('audit', 'audit', [CompletionResultType]::ParameterValue, 'export audit report (CSV or HTML) from journal and manifests')
            [CompletionResult]::new('run', 'run', [CompletionResultType]::ParameterValue, 'one-command workflow: scan, dedup plan, date sort (dry-run unless --apply)')
            [CompletionResult]::new('sort', 'sort', [CompletionResultType]::ParameterValue, 'primary workflow alias for run: scan, exact dedup plan, date sort')
            [CompletionResult]::new('clean', 'clean', [CompletionResultType]::ParameterValue, 'move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)')
            [CompletionResult]::new('eval', 'eval', [CompletionResultType]::ParameterValue, 'measure dedup false-positive and miss rates against a labeled set')
            [CompletionResult]::new('undo', 'undo', [CompletionResultType]::ParameterValue, 'undo journaled moves/removals; all history by default, or one op_id')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;scan' {
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;status' {
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;dedup' {
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('plan', 'plan', [CompletionResultType]::ParameterValue, 'compute duplicate groups and write a json plan; no files change')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;dedup;plan' {
            [CompletionResult]::new('--kinds', '--kinds', [CompletionResultType]::ParameterName, 'comma or space separated: exact, creation, resized, similar, video, all')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;dedup;apply' {
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'plan manifest; defaults to <data-dir>/manifests/dedup.plan.json')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'actually move copies into staging')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;dedup;help' {
            [CompletionResult]::new('plan', 'plan', [CompletionResultType]::ParameterValue, 'compute duplicate groups and write a json plan; no files change')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;dedup;help;plan' {
            break
        }
        'sift;dedup;help;apply' {
            break
        }
        'sift;dedup;help;help' {
            break
        }
        'sift;review' {
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list duplicate groups and current decisions')
            [CompletionResult]::new('keep', 'keep', [CompletionResultType]::ParameterValue, 'keep all copies in the selected groups')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'remove all copies in the selected groups')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;review;list' {
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;review;keep' {
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'plan')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;review;remove' {
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'plan')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;review;help' {
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list duplicate groups and current decisions')
            [CompletionResult]::new('keep', 'keep', [CompletionResultType]::ParameterValue, 'keep all copies in the selected groups')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'remove all copies in the selected groups')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;review;help;list' {
            break
        }
        'sift;review;help;keep' {
            break
        }
        'sift;review;help;remove' {
            break
        }
        'sift;review;help;help' {
            break
        }
        'sift;doctor' {
            [CompletionResult]::new('--model', '--model', [CompletionResultType]::ParameterName, 'optional model id to check')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;dates' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'group granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'destination layout under the date folder')
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'apply a reviewed dates plan; fails if the plan is stale')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            break
        }
        'sift;audit' {
            [CompletionResult]::new('--format', '--format', [CompletionResultType]::ParameterName, 'output format')
            [CompletionResult]::new('--file', '--file', [CompletionResultType]::ParameterName, 'output file; defaults to <data-dir>/manifests/audit.<csv|html>')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;run' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'group granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'destination layout under the date folder')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'move files into <out>/Dates/<date-label>/ (flat) or <out>/Dates/<date-label>/<folder-name>/<relative-path> (preserve)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            break
        }
        'sift;sort' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'group granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'destination layout under the date folder')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'move files into the managed date tree; dry-run by default')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help (see more with ''--help'')')
            break
        }
        'sift;clean' {
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'dedup plan manifest; defaults to <data-dir>/manifests/dedup.plan.json')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'actually move duplicate copies to trash')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;eval' {
            [CompletionResult]::new('--set', '--set', [CompletionResultType]::ParameterName, 'directory with media files and labels.json')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;undo' {
            [CompletionResult]::new('--op', '--op', [CompletionResultType]::ParameterName, 'only undo journal entries for this operation id (list ids with `sift audit --format csv`)')
            [CompletionResult]::new('--out', '--out', [CompletionResultType]::ParameterName, 'explicit media output root; default sorts in place under <root>/Sift')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'library root selector when the catalog has multiple roots')
            [CompletionResult]::new('--config-dir', '--config-dir', [CompletionResultType]::ParameterName, 'config directory for taxonomy.toml (default: platform config dir)')
            [CompletionResult]::new('--state-dir', '--state-dir', [CompletionResultType]::ParameterName, 'state directory for catalog, manifests, journal, doctor (default: platform state dir)')
            [CompletionResult]::new('--data-dir', '--data-dir', [CompletionResultType]::ParameterName, 'compatibility alias for --state-dir (default: platform state dir)')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'cache directory for frames and indices (default: platform cache dir)')
            [CompletionResult]::new('--catalog', '--catalog', [CompletionResultType]::ParameterName, 'catalog sqlite path (overrides <data-dir>/catalog.sqlite)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'worker threads')
            [CompletionResult]::new('--model-dir', '--model-dir', [CompletionResultType]::ParameterName, 'local model directory (default: <cache-dir>/models)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr (stdout json stays clean)')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output (never affects --json)')
            [CompletionResult]::new('--dry-run', '--dry-run', [CompletionResultType]::ParameterName, 'preview without changing files or journal')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'machine-readable json on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never prompt or read stdin; never authorizes mutation (mutations still need explicit --apply/subcommand)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;help' {
            [CompletionResult]::new('scan', 'scan', [CompletionResultType]::ParameterValue, 'walk roots and index media metadata + content hashes')
            [CompletionResult]::new('status', 'status', [CompletionResultType]::ParameterValue, 'show catalog counts')
            [CompletionResult]::new('dedup', 'dedup', [CompletionResultType]::ParameterValue, 'deduplication commands')
            [CompletionResult]::new('review', 'review', [CompletionResultType]::ParameterValue, 'review duplicate decisions without a browser page')
            [CompletionResult]::new('doctor', 'doctor', [CompletionResultType]::ParameterValue, 'write a support diagnostics bundle and print environment/root/model checks')
            [CompletionResult]::new('dates', 'dates', [CompletionResultType]::ParameterValue, 'move media into dated folders; dry-run unless --apply; default week')
            [CompletionResult]::new('audit', 'audit', [CompletionResultType]::ParameterValue, 'export audit report (CSV or HTML) from journal and manifests')
            [CompletionResult]::new('run', 'run', [CompletionResultType]::ParameterValue, 'one-command workflow: scan, dedup plan, date sort (dry-run unless --apply)')
            [CompletionResult]::new('sort', 'sort', [CompletionResultType]::ParameterValue, 'primary workflow alias for run: scan, exact dedup plan, date sort')
            [CompletionResult]::new('clean', 'clean', [CompletionResultType]::ParameterValue, 'move verified duplicate copies to the OS trash/recycle bin (dry-run unless --apply)')
            [CompletionResult]::new('eval', 'eval', [CompletionResultType]::ParameterValue, 'measure dedup false-positive and miss rates against a labeled set')
            [CompletionResult]::new('undo', 'undo', [CompletionResultType]::ParameterValue, 'undo journaled moves/removals; all history by default, or one op_id')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;help;scan' {
            break
        }
        'sift;help;status' {
            break
        }
        'sift;help;dedup' {
            [CompletionResult]::new('plan', 'plan', [CompletionResultType]::ParameterValue, 'compute duplicate groups and write a json plan; no files change')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'move duplicate copies into <out>/Duplicates/Staged/<plan-hash>/; dry-run unless --apply')
            break
        }
        'sift;help;dedup;plan' {
            break
        }
        'sift;help;dedup;apply' {
            break
        }
        'sift;help;review' {
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list duplicate groups and current decisions')
            [CompletionResult]::new('keep', 'keep', [CompletionResultType]::ParameterValue, 'keep all copies in the selected groups')
            [CompletionResult]::new('remove', 'remove', [CompletionResultType]::ParameterValue, 'remove all copies in the selected groups')
            break
        }
        'sift;help;review;list' {
            break
        }
        'sift;help;review;keep' {
            break
        }
        'sift;help;review;remove' {
            break
        }
        'sift;help;doctor' {
            break
        }
        'sift;help;dates' {
            break
        }
        'sift;help;audit' {
            break
        }
        'sift;help;run' {
            break
        }
        'sift;help;sort' {
            break
        }
        'sift;help;clean' {
            break
        }
        'sift;help;eval' {
            break
        }
        'sift;help;undo' {
            break
        }
        'sift;help;help' {
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
