
valid_origin() {
    local value=${1#https://} host port
    value=${value%/}
    if [[ $value =~ ^\[([a-fA-F0-9:]+)\](:[0-9]+)?$ ]]; then
        host=${BASH_REMATCH[1]}
        port=${BASH_REMATCH[2]}
        valid_ip "$host" || return 1
    elif [[ $value =~ ^([a-zA-Z0-9.-]+)(:[0-9]+)?$ ]]; then
        host=${BASH_REMATCH[1]}
        port=${BASH_REMATCH[2]}
        valid_host "$host" || return 1
    else
        return 1
    fi
    [[ -z $port ]] || valid_port "${port#:}"
}

valid_email() { [[ $1 =~ ^[a-zA-Z0-9._%+-]+@([a-zA-Z0-9.-]+\.[a-zA-Z0-9-]+)$ && ${#1} -le 254 ]] && valid_host "${1#*@}"; }
valid_sender() { [[ ${#1} -le 100 && $1 != *'<'* && $1 != *'>'* ]]; }
valid_dsn() { [[ $1 =~ ^postgres(ql)?://[^[:space:]]+$ ]]; }
valid_pool_size() { [[ $1 =~ ^[1-9][0-9]{0,3}$ ]]; }
valid_resend() { [[ $1 =~ ^[!-~]+$ && ${#1} -le 1024 ]]; }
valid_username() { [[ ${#1} -le 320 && $1 != ' '* && $1 != *' ' ]]; }
valid_password() { [[ -n $1 && ${#1} -le 4096 ]]; }

panel_mail() {
    step 'Mail' 'Account verification and password resets'
    choose 'Mail service' 1 'Resend with an API key' 'SMTP with TLS or STARTTLS'
    if [[ $REPLY == 1 ]]; then
        provider=resend
        ask 'Resend API key (hidden)' '' valid_resend 'Paste a key without spaces.' secret
        resend=$REPLY
    else
        provider=smtp
        ask 'SMTP server' '' valid_host 'Enter a hostname or IP without a port.'
        smtp_host=$REPLY
        choose 'Encryption' 1 'STARTTLS on port 587' 'TLS on port 465'
        if [[ $REPLY == 1 ]]; then smtp_security=starttls; smtp_port=587
        else smtp_security=tls; smtp_port=465; fi
        ask 'SMTP port' "$smtp_port" valid_port 'Enter a port from 1 to 65535.'
        smtp_port=$REPLY
        ask 'Username (leave blank for a trusted relay)' '' valid_username 'Use up to 320 characters without surrounding spaces.'
        smtp_user=$REPLY
        if [[ -n $smtp_user ]]; then
            ask 'SMTP password (hidden)' '' valid_password 'Enter a password.' secret
            smtp_pass=$REPLY
        fi
    fi
    ask 'Verified sender email' '' valid_email 'Use a bare address like hello@example.com.'
    sender_address=$REPLY
    ask 'Sender name' Vertex valid_sender 'Use up to 100 characters without angle brackets.'
    sender_name=$REPLY
}

panel_settings() {
    step 'vPanel' 'API and frontend'
    choose 'Build' 1 'Nightly · latest successful main builds' 'Latest matching stable release' 'Specific release tag'
    case $REPLY in
        1) version=nightly; channel=nightly ;;
        2) version=''; channel=stable ;;
        3) ask 'Release tag' '' valid_tag 'Use a tag like v1.2.3.'
           version=$REPLY; channel=$version ;;
    esac
    if [[ -L /opt/vpanel/current ]]; then
        echo '  Found an installation. Updating keeps /etc/vpanel/.env and its keys.'
        echo '  Back up PostgreSQL before upgrading. Startup applies migrations.'
        panel_mode=update
        return
    fi
    [[ ! -e /opt/vpanel/current && ! -d /etc/vpanel ]] ||
        fail 'Found an incomplete installation. Check /etc/vpanel and /opt/vpanel/current before continuing.'
    choose 'Configuration' 1 'Set up a new panel' 'Use a complete .env file (restore or replica)'
    if [[ $REPLY == 2 ]]; then
        panel_mode=restore
        echo '  Use the original encryption keys and API_HOST=127.0.0.1:22016.'
        ask 'Absolute path to the protected .env' '' absolute_path 'Enter an absolute path without spaces.'
        input=$REPLY
        return
    fi
    panel_mode=new
    echo '  Use the domain your users will visit. Setup prints proxy settings at the end.'
    ask 'Panel domain or HTTPS origin' '' valid_origin 'Try panel.example.com without a path.'
    origin=${REPLY#https://}
    origin=https://${origin%/}
    ask 'Your email for the owner instructions' '' valid_email 'Enter your email, e.g. you@example.com.'
    owner=$REPLY
    step 'PostgreSQL' 'Where should vPanel store its data?'
    choose 'Database' 1 'Create a local database with peer authentication' 'Connect to an empty PostgreSQL database'
    if [[ $REPLY == 1 ]]; then
        local_db=true
        dsn='postgres:///vpanel?host=/var/run/postgresql&user=vpanel-api'
        echo '  Uses the local socket and creates the vpanel database and vpanel-api role.'
    else
        echo '  For an existing panel, restore its .env instead to keep the original keys.'
        ask 'PostgreSQL URL (hidden)' '' valid_dsn 'Use postgres:// or postgresql:// and encode special characters.' secret
        dsn=$REPLY
    fi
    ask 'Maximum database connections' 10 valid_pool_size 'Enter a positive number up to 9999.'
    db_limit=$REPLY
    panel_mail
}

# Escape dotenvy double-quoted values. Never run or source a configuration file.
setting() {
    local value=$2
    value=${value//\\/\\\\}
    value=${value//\"/\\\"}
    value=${value//\$/\\\$}
    printf '%s="%s"\n' "$1" "$value"
}

write_panel_config() {
    local key
    key=$(openssl rand -base64 32) || fail 'Cannot generate an encryption key.'
    setting DB_DSN "$dsn"
    setting API_HOST '127.0.0.1:22016'
    setting DB_MAX_CONNECTIONS "$db_limit"
    setting RUST_LOG 'vpanel_api=info,tower_http=info'
    setting FRONTEND_URL "$origin"
    setting MAIL_PROVIDER "$provider"
    setting EMAIL_FROM_ADDRESS "$sender_address"
    setting EMAIL_FROM_NAME "$sender_name"
    if [[ $provider == resend ]]; then
        setting RESEND_API_KEY "$resend"
    else
        setting SMTP_HOST "$smtp_host"
        setting SMTP_PORT "$smtp_port"
        setting SMTP_SECURITY "$smtp_security"
        setting SMTP_USERNAME "$smtp_user"
        setting SMTP_PASSWORD "${smtp_pass:-}"
    fi
    setting ENCRYPTION_KEYS "1:$key"
    setting ENCRYPTION_ACTIVE_KEY_ID 1
}

install_panel() {
    local args=(--non-interactive)
    if ! $start; then args+=(--no-start); fi
    case $panel_mode in
        new)
            (umask 077; write_panel_config > "$work/panel.env")
            args+=(--config "$work/panel.env")
            if $local_db; then
                # Only static functions cross this boundary, never user answers.
                "${root[@]}" bash -euo pipefail -c "$(declare -f fail confirm ask yes_no prepare_postgres)
                    blue=''; reset=''; prepare_postgres"
            fi ;;
        restore) args+=(--config "$input") ;;
        update) args+=(--replace) ;;
    esac
    "${root[@]}" bash "$work/deploy/setup.sh" "${args[@]}" </dev/null
}
