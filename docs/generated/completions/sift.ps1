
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
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('-V', '-V ', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('library', 'library', [CompletionResultType]::ParameterValue, 'root-local library state commands')
            [CompletionResult]::new('plan', 'plan', [CompletionResultType]::ParameterValue, 'sealed plan commands')
            [CompletionResult]::new('scan', 'scan', [CompletionResultType]::ParameterValue, 'update the derived catalog cache; advances revision only on file changes')
            [CompletionResult]::new('undo', 'undo', [CompletionResultType]::ParameterValue, 'prepare or apply an undo plan for one operation')
            [CompletionResult]::new('dates', 'dates', [CompletionResultType]::ParameterValue, 'create or apply a calendar date plan')
            [CompletionResult]::new('sort', 'sort', [CompletionResultType]::ParameterValue, 'create and optionally apply a calendar date plan for one library')
            [CompletionResult]::new('run', 'run', [CompletionResultType]::ParameterValue, 'compatibility alias for one-library sort')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;library' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('init', 'init', [CompletionResultType]::ParameterValue, 'create Sift/.sift state without scanning or moving media')
            [CompletionResult]::new('info', 'info', [CompletionResultType]::ParameterValue, 'info')
            [CompletionResult]::new('validate', 'validate', [CompletionResultType]::ParameterValue, 'validate')
            [CompletionResult]::new('set-time-zone', 'set-time-zone', [CompletionResultType]::ParameterValue, 'set-time-zone')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;library;init' {
            [CompletionResult]::new('--name', '--name', [CompletionResultType]::ParameterName, 'name')
            [CompletionResult]::new('--time-zone', '--time-zone', [CompletionResultType]::ParameterName, 'time-zone')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;library;info' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;library;validate' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;library;set-time-zone' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;library;help' {
            [CompletionResult]::new('init', 'init', [CompletionResultType]::ParameterValue, 'create Sift/.sift state without scanning or moving media')
            [CompletionResult]::new('info', 'info', [CompletionResultType]::ParameterValue, 'info')
            [CompletionResult]::new('validate', 'validate', [CompletionResultType]::ParameterValue, 'validate')
            [CompletionResult]::new('set-time-zone', 'set-time-zone', [CompletionResultType]::ParameterValue, 'set-time-zone')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;library;help;init' {
            break
        }
        'sift;library;help;info' {
            break
        }
        'sift;library;help;validate' {
            break
        }
        'sift;library;help;set-time-zone' {
            break
        }
        'sift;library;help;help' {
            break
        }
        'sift;plan' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('create', 'create', [CompletionResultType]::ParameterValue, 'create and seal a plan; never moves media')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'show')
            [CompletionResult]::new('items', 'items', [CompletionResultType]::ParameterValue, 'items')
            [CompletionResult]::new('edit', 'edit', [CompletionResultType]::ParameterValue, 'edit')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'apply')
            [CompletionResult]::new('discard', 'discard', [CompletionResultType]::ParameterValue, 'discard')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;plan;create' {
            [CompletionResult]::new('--mode', '--mode', [CompletionResultType]::ParameterName, 'mode')
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'layout')
            [CompletionResult]::new('--day-name', '--day-name', [CompletionResultType]::ParameterName, 'day-name')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;list' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;show' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;items' {
            [CompletionResult]::new('--group', '--group', [CompletionResultType]::ParameterName, 'group')
            [CompletionResult]::new('--limit', '--limit', [CompletionResultType]::ParameterName, 'limit')
            [CompletionResult]::new('--cursor', '--cursor', [CompletionResultType]::ParameterName, 'cursor')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;edit' {
            [CompletionResult]::new('--exclude', '--exclude', [CompletionResultType]::ParameterName, 'exclude')
            [CompletionResult]::new('--include', '--include', [CompletionResultType]::ParameterName, 'include')
            [CompletionResult]::new('--skip-group', '--skip-group', [CompletionResultType]::ParameterName, 'skip-group')
            [CompletionResult]::new('--unskip-group', '--unskip-group', [CompletionResultType]::ParameterName, 'unskip-group')
            [CompletionResult]::new('--rename-group', '--rename-group', [CompletionResultType]::ParameterName, 'rename-group')
            [CompletionResult]::new('--merge-groups', '--merge-groups', [CompletionResultType]::ParameterName, 'merge-groups')
            [CompletionResult]::new('--name', '--name', [CompletionResultType]::ParameterName, 'name')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;apply' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;discard' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;plan;help' {
            [CompletionResult]::new('create', 'create', [CompletionResultType]::ParameterValue, 'create and seal a plan; never moves media')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'show')
            [CompletionResult]::new('items', 'items', [CompletionResultType]::ParameterValue, 'items')
            [CompletionResult]::new('edit', 'edit', [CompletionResultType]::ParameterValue, 'edit')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'apply')
            [CompletionResult]::new('discard', 'discard', [CompletionResultType]::ParameterValue, 'discard')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;plan;help;create' {
            break
        }
        'sift;plan;help;list' {
            break
        }
        'sift;plan;help;show' {
            break
        }
        'sift;plan;help;items' {
            break
        }
        'sift;plan;help;edit' {
            break
        }
        'sift;plan;help;apply' {
            break
        }
        'sift;plan;help;discard' {
            break
        }
        'sift;plan;help;help' {
            break
        }
        'sift;scan' {
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;undo' {
            [CompletionResult]::new('--op', '--op', [CompletionResultType]::ParameterName, 'op')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--dry-run', '--dry-run', [CompletionResultType]::ParameterName, 'dry-run')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;dates' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'layout')
            [CompletionResult]::new('--day-name', '--day-name', [CompletionResultType]::ParameterName, 'day-name')
            [CompletionResult]::new('--plan', '--plan', [CompletionResultType]::ParameterName, 'plan')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--root', '--root', [CompletionResultType]::ParameterName, 'short-lived alias for --library')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'apply')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;sort' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'layout')
            [CompletionResult]::new('--day-name', '--day-name', [CompletionResultType]::ParameterName, 'day-name')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'apply')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;run' {
            [CompletionResult]::new('--granularity', '--granularity', [CompletionResultType]::ParameterName, 'granularity')
            [CompletionResult]::new('--layout', '--layout', [CompletionResultType]::ParameterName, 'layout')
            [CompletionResult]::new('--day-name', '--day-name', [CompletionResultType]::ParameterName, 'day-name')
            [CompletionResult]::new('--library', '--library', [CompletionResultType]::ParameterName, 'one library root; SIFT_LIBRARY is also accepted')
            [CompletionResult]::new('--cache-dir', '--cache-dir', [CompletionResultType]::ParameterName, 'disposable cache directory (never library state)')
            [CompletionResult]::new('--progress', '--progress', [CompletionResultType]::ParameterName, 'progress display on stderr')
            [CompletionResult]::new('--color', '--color', [CompletionResultType]::ParameterName, 'colorize human output')
            [CompletionResult]::new('--apply', '--apply', [CompletionResultType]::ParameterName, 'apply')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'one JSON envelope on stdout')
            [CompletionResult]::new('--no-input', '--no-input', [CompletionResultType]::ParameterName, 'never read stdin; never authorizes mutation')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            break
        }
        'sift;help' {
            [CompletionResult]::new('library', 'library', [CompletionResultType]::ParameterValue, 'root-local library state commands')
            [CompletionResult]::new('plan', 'plan', [CompletionResultType]::ParameterValue, 'sealed plan commands')
            [CompletionResult]::new('scan', 'scan', [CompletionResultType]::ParameterValue, 'update the derived catalog cache; advances revision only on file changes')
            [CompletionResult]::new('undo', 'undo', [CompletionResultType]::ParameterValue, 'prepare or apply an undo plan for one operation')
            [CompletionResult]::new('dates', 'dates', [CompletionResultType]::ParameterValue, 'create or apply a calendar date plan')
            [CompletionResult]::new('sort', 'sort', [CompletionResultType]::ParameterValue, 'create and optionally apply a calendar date plan for one library')
            [CompletionResult]::new('run', 'run', [CompletionResultType]::ParameterValue, 'compatibility alias for one-library sort')
            [CompletionResult]::new('help', 'help', [CompletionResultType]::ParameterValue, 'Print this message or the help of the given subcommand(s)')
            break
        }
        'sift;help;library' {
            [CompletionResult]::new('init', 'init', [CompletionResultType]::ParameterValue, 'create Sift/.sift state without scanning or moving media')
            [CompletionResult]::new('info', 'info', [CompletionResultType]::ParameterValue, 'info')
            [CompletionResult]::new('validate', 'validate', [CompletionResultType]::ParameterValue, 'validate')
            [CompletionResult]::new('set-time-zone', 'set-time-zone', [CompletionResultType]::ParameterValue, 'set-time-zone')
            break
        }
        'sift;help;library;init' {
            break
        }
        'sift;help;library;info' {
            break
        }
        'sift;help;library;validate' {
            break
        }
        'sift;help;library;set-time-zone' {
            break
        }
        'sift;help;plan' {
            [CompletionResult]::new('create', 'create', [CompletionResultType]::ParameterValue, 'create and seal a plan; never moves media')
            [CompletionResult]::new('list', 'list', [CompletionResultType]::ParameterValue, 'list')
            [CompletionResult]::new('show', 'show', [CompletionResultType]::ParameterValue, 'show')
            [CompletionResult]::new('items', 'items', [CompletionResultType]::ParameterValue, 'items')
            [CompletionResult]::new('edit', 'edit', [CompletionResultType]::ParameterValue, 'edit')
            [CompletionResult]::new('apply', 'apply', [CompletionResultType]::ParameterValue, 'apply')
            [CompletionResult]::new('discard', 'discard', [CompletionResultType]::ParameterValue, 'discard')
            break
        }
        'sift;help;plan;create' {
            break
        }
        'sift;help;plan;list' {
            break
        }
        'sift;help;plan;show' {
            break
        }
        'sift;help;plan;items' {
            break
        }
        'sift;help;plan;edit' {
            break
        }
        'sift;help;plan;apply' {
            break
        }
        'sift;help;plan;discard' {
            break
        }
        'sift;help;scan' {
            break
        }
        'sift;help;undo' {
            break
        }
        'sift;help;dates' {
            break
        }
        'sift;help;sort' {
            break
        }
        'sift;help;run' {
            break
        }
        'sift;help;help' {
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
