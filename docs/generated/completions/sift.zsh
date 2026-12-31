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
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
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
            (library)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
":: :_sift__subcmd__library_commands" \
"*::: :->library" \
&& ret=0

    case $state in
    (library)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-library-command-$line[1]:"
        case $line[1] in
            (init)
_arguments "${_arguments_options[@]}" : \
'--name=[]:NAME:_default' \
'--time-zone=[]:TIME_ZONE:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':dir:_files' \
&& ret=0
;;
(info)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(validate)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(set-time-zone)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':zone:_default' \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__library__subcmd__help_commands" \
"*::: :->help" \
&& ret=0

    case $state in
    (help)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-library-help-command-$line[1]:"
        case $line[1] in
            (init)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(info)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(validate)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(set-time-zone)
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
(plan)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
":: :_sift__subcmd__plan_commands" \
"*::: :->plan" \
&& ret=0

    case $state in
    (plan)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-plan-command-$line[1]:"
        case $line[1] in
            (create)
_arguments "${_arguments_options[@]}" : \
'--mode=[]:MODE:_default' \
'--granularity=[]:GRANULARITY:(year month week smart-days)' \
'--layout=[]:LAYOUT:(flat preserve)' \
'*--day-name=[]:DAY_NAME:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(list)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(show)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':plan:_default' \
&& ret=0
;;
(items)
_arguments "${_arguments_options[@]}" : \
'--group=[]:GROUP:_default' \
'--limit=[]:LIMIT:_default' \
'--cursor=[]:CURSOR:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':plan:_default' \
&& ret=0
;;
(edit)
_arguments "${_arguments_options[@]}" : \
'*--exclude=[]:EXCLUDE:_default' \
'*--include=[]:INCLUDE:_default' \
'*--skip-group=[]:SKIP_GROUP:_default' \
'*--unskip-group=[]:UNSKIP_GROUP:_default' \
'*--rename-group=[]:GROUP_ID:_default:GROUP_ID:_default' \
'*--merge-groups=[]:MERGE_GROUPS:_default' \
'--name=[]:NAME:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':plan:_default' \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':plan:_default' \
&& ret=0
;;
(discard)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
':plan:_default' \
&& ret=0
;;
(help)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__plan__subcmd__help_commands" \
"*::: :->help" \
&& ret=0

    case $state in
    (help)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-plan-help-command-$line[1]:"
        case $line[1] in
            (create)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(list)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(show)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(items)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(edit)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(discard)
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
(scan)
_arguments "${_arguments_options[@]}" : \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(undo)
_arguments "${_arguments_options[@]}" : \
'--op=[]:OP:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--dry-run[]' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(dates)
_arguments "${_arguments_options[@]}" : \
'--granularity=[]:GRANULARITY:(year month week smart-days)' \
'--layout=[]:LAYOUT:(flat preserve)' \
'*--day-name=[]:DAY_NAME:_default' \
'--plan=[]:PLAN:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--root=[short-lived alias for --library]:ROOT:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--apply[]' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
&& ret=0
;;
(sort)
_arguments "${_arguments_options[@]}" : \
'--granularity=[]:GRANULARITY:(year month week smart-days)' \
'--layout=[]:LAYOUT:(flat preserve)' \
'*--day-name=[]:DAY_NAME:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--apply[]' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
'::root:_files' \
&& ret=0
;;
(run)
_arguments "${_arguments_options[@]}" : \
'--granularity=[]:GRANULARITY:(year month week smart-days)' \
'--layout=[]:LAYOUT:(flat preserve)' \
'*--day-name=[]:DAY_NAME:_default' \
'--library=[one library root; SIFT_LIBRARY is also accepted]:LIBRARY:_files' \
'--cache-dir=[disposable cache directory (never library state)]:CACHE_DIR:_files' \
'--progress=[progress display on stderr]:PROGRESS:(auto always never)' \
'--color=[colorize human output]:COLOR:(auto always never)' \
'--apply[]' \
'--json[one JSON envelope on stdout]' \
'--no-input[never read stdin; never authorizes mutation]' \
'-h[Print help]' \
'--help[Print help]' \
'::root:_files' \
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
            (library)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__help__subcmd__library_commands" \
"*::: :->library" \
&& ret=0

    case $state in
    (library)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-help-library-command-$line[1]:"
        case $line[1] in
            (init)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(info)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(validate)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(set-time-zone)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
(plan)
_arguments "${_arguments_options[@]}" : \
":: :_sift__subcmd__help__subcmd__plan_commands" \
"*::: :->plan" \
&& ret=0

    case $state in
    (plan)
        words=($line[1] "${words[@]}")
        (( CURRENT += 1 ))
        curcontext="${curcontext%:*:*}:sift-help-plan-command-$line[1]:"
        case $line[1] in
            (create)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(list)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(show)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(items)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(edit)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(apply)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(discard)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
        esac
    ;;
esac
;;
(scan)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(undo)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(dates)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(sort)
_arguments "${_arguments_options[@]}" : \
&& ret=0
;;
(run)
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
'library:root-local library state commands' \
'plan:sealed plan commands' \
'scan:update the derived catalog cache; advances revision only on file changes' \
'undo:prepare or apply an undo plan for one operation' \
'dates:create or apply a calendar date plan' \
'sort:create and optionally apply a calendar date plan for one library' \
'run:compatibility alias for one-library sort' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift commands' commands "$@"
}
(( $+functions[_sift__subcmd__dates_commands] )) ||
_sift__subcmd__dates_commands() {
    local commands; commands=()
    _describe -t commands 'sift dates commands' commands "$@"
}
(( $+functions[_sift__subcmd__help_commands] )) ||
_sift__subcmd__help_commands() {
    local commands; commands=(
'library:root-local library state commands' \
'plan:sealed plan commands' \
'scan:update the derived catalog cache; advances revision only on file changes' \
'undo:prepare or apply an undo plan for one operation' \
'dates:create or apply a calendar date plan' \
'sort:create and optionally apply a calendar date plan for one library' \
'run:compatibility alias for one-library sort' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift help commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__dates_commands] )) ||
_sift__subcmd__help__subcmd__dates_commands() {
    local commands; commands=()
    _describe -t commands 'sift help dates commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__library_commands] )) ||
_sift__subcmd__help__subcmd__library_commands() {
    local commands; commands=(
'init:create Sift/.sift state without scanning or moving media' \
'info:' \
'validate:' \
'set-time-zone:' \
    )
    _describe -t commands 'sift help library commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__library__subcmd__info_commands] )) ||
_sift__subcmd__help__subcmd__library__subcmd__info_commands() {
    local commands; commands=()
    _describe -t commands 'sift help library info commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__library__subcmd__init_commands] )) ||
_sift__subcmd__help__subcmd__library__subcmd__init_commands() {
    local commands; commands=()
    _describe -t commands 'sift help library init commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__library__subcmd__set-time-zone_commands] )) ||
_sift__subcmd__help__subcmd__library__subcmd__set-time-zone_commands() {
    local commands; commands=()
    _describe -t commands 'sift help library set-time-zone commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__library__subcmd__validate_commands] )) ||
_sift__subcmd__help__subcmd__library__subcmd__validate_commands() {
    local commands; commands=()
    _describe -t commands 'sift help library validate commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan_commands] )) ||
_sift__subcmd__help__subcmd__plan_commands() {
    local commands; commands=(
'create:create and seal a plan; never moves media' \
'list:' \
'show:' \
'items:' \
'edit:' \
'apply:' \
'discard:' \
    )
    _describe -t commands 'sift help plan commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__apply_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__create_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__create_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan create commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__discard_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__discard_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan discard commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__edit_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__edit_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan edit commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__items_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__items_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan items commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__list_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan list commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__plan__subcmd__show_commands] )) ||
_sift__subcmd__help__subcmd__plan__subcmd__show_commands() {
    local commands; commands=()
    _describe -t commands 'sift help plan show commands' commands "$@"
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
(( $+functions[_sift__subcmd__help__subcmd__sort_commands] )) ||
_sift__subcmd__help__subcmd__sort_commands() {
    local commands; commands=()
    _describe -t commands 'sift help sort commands' commands "$@"
}
(( $+functions[_sift__subcmd__help__subcmd__undo_commands] )) ||
_sift__subcmd__help__subcmd__undo_commands() {
    local commands; commands=()
    _describe -t commands 'sift help undo commands' commands "$@"
}
(( $+functions[_sift__subcmd__library_commands] )) ||
_sift__subcmd__library_commands() {
    local commands; commands=(
'init:create Sift/.sift state without scanning or moving media' \
'info:' \
'validate:' \
'set-time-zone:' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift library commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help_commands] )) ||
_sift__subcmd__library__subcmd__help_commands() {
    local commands; commands=(
'init:create Sift/.sift state without scanning or moving media' \
'info:' \
'validate:' \
'set-time-zone:' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift library help commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__library__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift library help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help__subcmd__info_commands] )) ||
_sift__subcmd__library__subcmd__help__subcmd__info_commands() {
    local commands; commands=()
    _describe -t commands 'sift library help info commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help__subcmd__init_commands] )) ||
_sift__subcmd__library__subcmd__help__subcmd__init_commands() {
    local commands; commands=()
    _describe -t commands 'sift library help init commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help__subcmd__set-time-zone_commands] )) ||
_sift__subcmd__library__subcmd__help__subcmd__set-time-zone_commands() {
    local commands; commands=()
    _describe -t commands 'sift library help set-time-zone commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__help__subcmd__validate_commands] )) ||
_sift__subcmd__library__subcmd__help__subcmd__validate_commands() {
    local commands; commands=()
    _describe -t commands 'sift library help validate commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__info_commands] )) ||
_sift__subcmd__library__subcmd__info_commands() {
    local commands; commands=()
    _describe -t commands 'sift library info commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__init_commands] )) ||
_sift__subcmd__library__subcmd__init_commands() {
    local commands; commands=()
    _describe -t commands 'sift library init commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__set-time-zone_commands] )) ||
_sift__subcmd__library__subcmd__set-time-zone_commands() {
    local commands; commands=()
    _describe -t commands 'sift library set-time-zone commands' commands "$@"
}
(( $+functions[_sift__subcmd__library__subcmd__validate_commands] )) ||
_sift__subcmd__library__subcmd__validate_commands() {
    local commands; commands=()
    _describe -t commands 'sift library validate commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan_commands] )) ||
_sift__subcmd__plan_commands() {
    local commands; commands=(
'create:create and seal a plan; never moves media' \
'list:' \
'show:' \
'items:' \
'edit:' \
'apply:' \
'discard:' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift plan commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__apply_commands] )) ||
_sift__subcmd__plan__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__create_commands] )) ||
_sift__subcmd__plan__subcmd__create_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan create commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__discard_commands] )) ||
_sift__subcmd__plan__subcmd__discard_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan discard commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__edit_commands] )) ||
_sift__subcmd__plan__subcmd__edit_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan edit commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help_commands] )) ||
_sift__subcmd__plan__subcmd__help_commands() {
    local commands; commands=(
'create:create and seal a plan; never moves media' \
'list:' \
'show:' \
'items:' \
'edit:' \
'apply:' \
'discard:' \
'help:Print this message or the help of the given subcommand(s)' \
    )
    _describe -t commands 'sift plan help commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__apply_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__apply_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help apply commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__create_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__create_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help create commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__discard_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__discard_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help discard commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__edit_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__edit_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help edit commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__help_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__help_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help help commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__items_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__items_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help items commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__list_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help list commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__help__subcmd__show_commands] )) ||
_sift__subcmd__plan__subcmd__help__subcmd__show_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan help show commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__items_commands] )) ||
_sift__subcmd__plan__subcmd__items_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan items commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__list_commands] )) ||
_sift__subcmd__plan__subcmd__list_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan list commands' commands "$@"
}
(( $+functions[_sift__subcmd__plan__subcmd__show_commands] )) ||
_sift__subcmd__plan__subcmd__show_commands() {
    local commands; commands=()
    _describe -t commands 'sift plan show commands' commands "$@"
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
(( $+functions[_sift__subcmd__sort_commands] )) ||
_sift__subcmd__sort_commands() {
    local commands; commands=()
    _describe -t commands 'sift sort commands' commands "$@"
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
