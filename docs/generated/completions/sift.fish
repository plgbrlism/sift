# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_sift_global_optspecs
    string join \n library= root= json no-input cache-dir= progress= color= h/help V/version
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

complete -c sift -n "__fish_sift_needs_command" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_needs_command" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_needs_command" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_needs_command" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_needs_command" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_needs_command" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_needs_command" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_needs_command" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_needs_command" -s V -l version -d 'Print version'
complete -c sift -n "__fish_sift_needs_command" -f -a "library" -d 'root-local library state commands'
complete -c sift -n "__fish_sift_needs_command" -f -a "plan" -d 'sealed plan commands'
complete -c sift -n "__fish_sift_needs_command" -f -a "scan" -d 'update the derived catalog cache; advances revision only on file changes'
complete -c sift -n "__fish_sift_needs_command" -f -a "undo" -d 'prepare or apply an undo plan for one operation'
complete -c sift -n "__fish_sift_needs_command" -f -a "dates" -d 'create or apply a calendar date plan'
complete -c sift -n "__fish_sift_needs_command" -f -a "sort" -d 'create and optionally apply a calendar date plan for one library'
complete -c sift -n "__fish_sift_needs_command" -f -a "run" -d 'compatibility alias for one-library sort'
complete -c sift -n "__fish_sift_needs_command" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -f -a "init" -d 'create Sift/.sift state without scanning or moving media'
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -f -a "info"
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -f -a "validate"
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -f -a "set-time-zone"
complete -c sift -n "__fish_sift_using_subcommand library; and not __fish_seen_subcommand_from init info validate set-time-zone help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l name -r
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l time-zone -r
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from init" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from info" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from validate" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from set-time-zone" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from help" -f -a "init" -d 'create Sift/.sift state without scanning or moving media'
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from help" -f -a "info"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from help" -f -a "validate"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from help" -f -a "set-time-zone"
complete -c sift -n "__fish_sift_using_subcommand library; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "create" -d 'create and seal a plan; never moves media'
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "list"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "show"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "items"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "edit"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "apply"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "discard"
complete -c sift -n "__fish_sift_using_subcommand plan; and not __fish_seen_subcommand_from create list show items edit apply discard help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l mode -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l granularity -r -f -a "year\t''
month\t''
week\t''
smart-days\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l layout -r -f -a "flat\t''
preserve\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l day-name -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from create" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from show" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l group -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l limit -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l cursor -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from items" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l exclude -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l include -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l skip-group -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l unskip-group -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l rename-group -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l merge-groups -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l name -r
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from edit" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from apply" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from discard" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "create" -d 'create and seal a plan; never moves media'
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "list"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "show"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "items"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "edit"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "apply"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "discard"
complete -c sift -n "__fish_sift_using_subcommand plan; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand scan" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand scan" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand scan" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand scan" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand scan" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand scan" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand undo" -l op -r
complete -c sift -n "__fish_sift_using_subcommand undo" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand undo" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand undo" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand undo" -l dry-run
complete -c sift -n "__fish_sift_using_subcommand undo" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand undo" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand undo" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand dates" -l granularity -r -f -a "year\t''
month\t''
week\t''
smart-days\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l layout -r -f -a "flat\t''
preserve\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l day-name -r
complete -c sift -n "__fish_sift_using_subcommand dates" -l plan -r
complete -c sift -n "__fish_sift_using_subcommand dates" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l root -d 'short-lived alias for --library' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand dates" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand dates" -l apply
complete -c sift -n "__fish_sift_using_subcommand dates" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand dates" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand dates" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand sort" -l granularity -r -f -a "year\t''
month\t''
week\t''
smart-days\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l layout -r -f -a "flat\t''
preserve\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l day-name -r
complete -c sift -n "__fish_sift_using_subcommand sort" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand sort" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand sort" -l apply
complete -c sift -n "__fish_sift_using_subcommand sort" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand sort" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand sort" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand run" -l granularity -r -f -a "year\t''
month\t''
week\t''
smart-days\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l layout -r -f -a "flat\t''
preserve\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l day-name -r
complete -c sift -n "__fish_sift_using_subcommand run" -l library -d 'one library root; SIFT_LIBRARY is also accepted' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l cache-dir -d 'disposable cache directory (never library state)' -r -F
complete -c sift -n "__fish_sift_using_subcommand run" -l progress -d 'progress display on stderr' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l color -d 'colorize human output' -r -f -a "auto\t''
always\t''
never\t''"
complete -c sift -n "__fish_sift_using_subcommand run" -l apply
complete -c sift -n "__fish_sift_using_subcommand run" -l json -d 'one JSON envelope on stdout'
complete -c sift -n "__fish_sift_using_subcommand run" -l no-input -d 'never read stdin; never authorizes mutation'
complete -c sift -n "__fish_sift_using_subcommand run" -s h -l help -d 'Print help'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "library" -d 'root-local library state commands'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "plan" -d 'sealed plan commands'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "scan" -d 'update the derived catalog cache; advances revision only on file changes'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "undo" -d 'prepare or apply an undo plan for one operation'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "dates" -d 'create or apply a calendar date plan'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "sort" -d 'create and optionally apply a calendar date plan for one library'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "run" -d 'compatibility alias for one-library sort'
complete -c sift -n "__fish_sift_using_subcommand help; and not __fish_seen_subcommand_from library plan scan undo dates sort run help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from library" -f -a "init" -d 'create Sift/.sift state without scanning or moving media'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from library" -f -a "info"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from library" -f -a "validate"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from library" -f -a "set-time-zone"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "create" -d 'create and seal a plan; never moves media'
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "list"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "show"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "items"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "edit"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "apply"
complete -c sift -n "__fish_sift_using_subcommand help; and __fish_seen_subcommand_from plan" -f -a "discard"
