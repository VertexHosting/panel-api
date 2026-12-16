
review() {
    step 'Review' 'Check your choices'
    if $panel; then
        detail vPanel "$panel_mode · $channel · /opt/vpanel"
        detail 'API / frontend' '127.0.0.1 · 22016 / 22017'
        if [[ $panel_mode == new ]]; then
            detail 'Panel address' "$origin"
            detail 'Owner instructions' "$owner"
            if $local_db; then detail PostgreSQL 'new local database, vpanel'
            else detail PostgreSQL 'supplied URL (hidden)'; fi
            detail Connections "$db_limit"
            detail Sender "$sender_name <$sender_address> · $provider"
            if [[ $provider == smtp ]]; then detail SMTP "$smtp_host · $smtp_port · $smtp_security"; fi
        elif [[ $panel_mode == restore ]]; then
            detail Configuration "$input"
        fi
    fi
    if $node; then
        detail vNode "$node_mode · $node_tag · $node_dir"
        if [[ $node_mode == new ]]; then
            detail 'vNode API' "$node_host"
            detail Storage "$storage · $pool"
            detail Socket "$socket"
            detail Database "$node_database"
            if [[ -n ${storage_source:-} ]]; then detail Directory "$storage_source"; fi
            if [[ -n ${quota:-} ]]; then detail Quota "$quota GiB"; fi
            if [[ $storage == lvm ]]; then detail 'Thin provisioning' "${thin:-false}"; fi
        fi
    fi
    if $start; then detail Services 'enable at boot and start or restart now'
    else detail Services 'leave current state unchanged'; fi
    echo
    echo '  Setup leaves DNS, reverse proxies and firewalls alone.'
    echo '  Keep your backups. Starting services can apply database migrations.'
}

prerequisites() {
    local tool
    for tool in curl tar sha256sum awk flock systemctl; do
        command -v "$tool" >/dev/null || fail "Install $tool and rerun setup."
    done
    if (( EUID != 0 )); then
        command -v sudo >/dev/null || fail 'Use an account with sudo access.'
        root=(sudo)
    fi
    if $panel && [[ $panel_mode == new ]]; then
        command -v openssl >/dev/null || fail 'Install OpenSSL to generate an encryption key.'
    fi
    if $panel && [[ $panel_mode == restore ]]; then
        "${root[@]}" test -s "$input" || fail 'Cannot read the supplied configuration file.'
    fi
}

next_steps() {
    step 'Done' 'Next steps'
    if ! $start; then
        if $panel; then echo '  sudo systemctl enable --now vpanel-api vpanel-web'; fi
        if $node; then echo '  sudo systemctl enable --now vnode'; fi
        echo '  Restart services that were already running to apply the update.'
    fi
    if $panel; then
        echo '  Back up PostgreSQL and /etc/vpanel/.env together.'
        if [[ $panel_mode == new ]]; then
            printf '\n  Serve %s over HTTPS. Example Caddy site\n\n' "$origin"
            printf '  %s {\n' "${origin#https://}"
            echo '      reverse_proxy /v1/* 127.0.0.1:22016'
            echo '      reverse_proxy 127.0.0.1:22017'
            echo '  }'
            printf '\n  Register and verify %s, then run this on the panel host\n\n' "$owner"
            printf "  sudo sh -c 'cd /etc/vpanel && runuser -u vpanel-api -- /opt/vpanel/current/vpanel-api --bootstrap-owner %s'\n" "$owner"
        fi
    fi
    if $node; then
        echo '  Check vNode with sudo systemctl status vnode'
        if [[ $node_mode == new ]]; then
            printf '  In Administration → vNodes, register http://%s/v1 if reachable from the API.\n' "$node_host"
            echo '  For a remote panel, use an HTTPS proxy or an encrypted private network.'
            printf '  Copy API_TOKEN privately from %s/.env, without quotes or Bearer.\n' "$node_dir"
        fi
    fi
}

# Keep the controlling terminal scoped to setup. With curl | bash the parent
# must still reach EOF on the pipe once the last prompt is answered.
guide() (
    local preview=false target='' arch
    local panel=false node=false start=true local_db=false root=()
    while (( $# )); do
        case $1 in
            --help|-h)
                echo 'Vertex setup · bash installer [--both | --panel | --node] [--preview]'
                echo 'Choose services interactively if omitted. Preview stops before making changes.'
                return ;;
            --preview) preview=true ;;
            --panel|--node|--both)
                [[ -z $target ]] || fail 'Choose one of --both, --panel or --node.'
                target=$1 ;;
            *) fail "Unknown option $1. See --help." ;;
        esac
        shift
    done

    if ! $preview; then
        [[ $(uname -s) == Linux && -d /run/systemd/system ]] || fail 'Use a Linux systemd host or pass --preview.'
        case $(uname -m) in
            x86_64|amd64) arch=amd64 ;;
            aarch64|arm64) arch=arm64 ;;
            *) fail 'Use an amd64 or arm64 host.' ;;
        esac
    fi
    { exec </dev/tty; } 2>/dev/null || fail 'Run setup in an interactive terminal.'
    printf '\n%s  Vertex%s   vPanel + vNode setup\n' "$blue" "$reset"
    echo '  Press Enter for the value in brackets. Type :quit to cancel.'
    if $preview; then echo '  Preview only. Use example values for secrets.'; fi

    if [[ -z $target ]]; then
        step '01' 'What belongs on this machine?'
        choose 'Services' 1 'Both · one server for the panel and instances' 'vPanel only · API and frontend' 'vNode only · an instance host'
        case $REPLY in 1) target=--both ;; 2) target=--panel ;; 3) target=--node ;; esac
    else
        step '01' "Configure this host (${target#--})"
    fi
    if [[ $target != --node ]]; then panel=true; panel_settings; fi
    if [[ $target != --panel ]]; then
        node=true
        command -v python3 >/dev/null || fail 'Install Python 3 to validate IP addresses.'
        node_settings
    fi
    if ! confirm 'Enable and start the selected services now?' y; then start=false; fi
    review
    if $preview; then echo '  Preview complete. Nothing changed.'; return; fi
    if ! confirm 'Apply these settings?'; then echo '  Cancelled. Nothing changed.'; return; fi

    step '02' 'Check prerequisites and verify downloads'
    prerequisites
    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    trap 'exit 130' INT TERM HUP
    if $node; then stage_node; fi
    if $panel; then stage_panel "$arch"; fi
    unset GH_TOKEN GITHUB_TOKEN
    step '03' 'Set up the selected services'
    if $node; then prepare_node; fi
    if $panel; then install_panel; fi
    if $node; then install_node; fi
    next_steps
)

guide "$@"
