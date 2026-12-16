
# Read from the controlling terminal even if the script was piped into Bash.
bold='' blue='' reset=''
if [[ -t 1 && -z ${NO_COLOR:-} && ${TERM:-} != dumb ]]; then
    bold=$'\033[1m'
    blue=$'\033[1;94m'
    reset=$'\033[0m'
fi

fail() { printf '\nSetup stopped. %s\n' "$*" >&2; exit 1; }
step() { printf '\n%s%s%s  %s%s%s\n' "$blue" "$1" "$reset" "$bold" "$2" "$reset"; }
detail() { printf '  %-19s %s\n' "$1" "$2"; }

ask() {
    local label=$1 default=$2 check=$3 hint=$4 mode=${5:-plain} answer
    while true; do
        printf '  %s%s  %s›%s ' "$label" "${default:+ [$default]}" "$blue" "$reset" >&2
        if [[ $mode == secret ]]; then
            IFS= read -rs answer || fail 'Input ended.'
            printf '\n' >&2
        else
            IFS= read -r answer || fail 'Input ended.'
        fi
        answer=${answer:-$default}
        if [[ $answer == :quit ]]; then exit 0; fi
        if [[ $answer =~ [[:cntrl:]] ]]; then
            echo '  Enter a single line without control characters.' >&2
        elif "$check" "$answer"; then
            REPLY=$answer
            return
        else
            printf '  %s\n' "$hint" >&2
        fi
    done
}

yes_no() { [[ $1 =~ ^([Yy]([Ee][Ss])?|[Nn]([Oo])?)$ ]]; }
confirm() {
    ask "$1" "${2:-n}" yes_no 'Enter y or n.'
    [[ $REPLY == [yY]* ]]
}

choose() {
    local label=$1 default=$2 last i
    shift 2
    last=$#
    for ((i=1; i<=last; i++)); do
        printf '  %s%d%s   %s\n' "$blue" "$i" "$reset" "${!i}"
    done
    ask "$label" "$default" menu_choice "Choose a number from 1 to $last."
}
menu_choice() { [[ $1 =~ ^[1-9]$ ]] && (( $1 <= last )); }

valid_port() { [[ $1 =~ ^[0-9]{1,5}$ ]] && (( 10#$1 > 0 && 10#$1 < 65536 )); }
valid_tag() { [[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; }
absolute_path() { [[ $1 =~ ^(/[a-zA-Z0-9_.-]+)+$ && ! $1/ =~ /\.\.?/ ]]; }
valid_name() { [[ $1 =~ ^[a-zA-Z0-9_][a-zA-Z0-9._-]*$ ]]; }
valid_host() {
    local part parts
    if [[ $1 == *:* ]]; then valid_ip "$1"; return; fi
    [[ -n $1 && ${#1} -le 253 && $1 != *. ]] || return 1
    IFS=. read -ra parts <<<"$1"
    for part in "${parts[@]}"; do
        [[ $part =~ ^[a-zA-Z0-9-]{1,63}$ && $part != -* && $part != *- ]] || return 1
    done
}

valid_ip() {
    [[ $1 =~ ^[a-fA-F0-9:.]+$ ]] || return 1
    python3 -c 'import ipaddress,sys; ipaddress.ip_address(sys.argv[1])' "$1" 2>/dev/null
}
