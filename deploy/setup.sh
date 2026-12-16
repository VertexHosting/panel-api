#!/usr/bin/env bash
# Runs from the verified API package after both downloads have completed.
set -euo pipefail
umask 022

bundle=$(cd "$(dirname "$0")/.." && pwd)
prefix=/opt/vpanel
config=/etc/vpanel/.env
units=/etc/systemd/system
services=(vpanel-api.service vpanel-web.service)
interactive=true
replace=false
start=true
local_db=false
input=''
release=''

fail() { printf 'vPanel installation failed. %s\n' "$*" >&2; exit 1; }

confirm() {
    local answer
    read -r -p "$1 [y/N] " answer || fail 'No terminal input.'
    [[ $answer == [Yy] || $answer == [Yy][Ee][Ss] ]]
}

secret() {
    local value
    IFS= read -rs -p "$1: " value || fail 'No terminal input.'
    printf '\n' >&2
    [[ -n $value ]] || fail "$1 is required."
    printf '%s' "$value"
}

configure_mail() {
    local default_port
    resend='' smtp_host='' smtp_username='' smtp_password='' smtp_port='' smtp_security=''
    read -r -p 'Email provider (resend/smtp) [resend]: ' provider
    provider=${provider:-resend}
    case "$provider" in
        resend) resend=$(secret 'Resend API key') ;;
        smtp)
            read -r -p 'SMTP hostname: ' smtp_host
            [[ -n $smtp_host ]] || fail 'Enter the SMTP server hostname.'
            read -r -p 'SMTP encryption (starttls/tls) [starttls]: ' smtp_security
            smtp_security=${smtp_security:-starttls}
            case "$smtp_security" in
                tls) default_port=465 ;;
                starttls) default_port=587 ;;
                *) fail 'Choose starttls or tls.' ;;
            esac
            read -r -p "SMTP port [$default_port]: " smtp_port
            smtp_port=${smtp_port:-$default_port}
            [[ $smtp_port =~ ^[0-9]{1,5}$ ]] || fail 'Invalid SMTP port.'
            (( 10#$smtp_port >= 1 && 10#$smtp_port <= 65535 )) || fail 'Invalid SMTP port.'
            read -r -p 'SMTP username (empty for trusted relay): ' smtp_username
            if [[ -n $smtp_username ]]; then smtp_password=$(secret 'SMTP password'); fi
            ;;
        *) fail 'Choose resend or smtp.' ;;
    esac
}

configure() {
    command -v openssl >/dev/null || fail 'Install openssl to generate a new encryption key.'
    read -r -p 'Public panel origin (https://panel.example.com): ' origin
    [[ $origin =~ ^https://[a-zA-Z0-9.-]+(:[0-9]+)?/?$ ]] ||
        fail 'Enter the HTTPS origin without a path.'

    if confirm 'Create a local PostgreSQL database named vpanel with peer authentication?'; then
        local_db=true
        dsn='postgres:///vpanel?host=/var/run/postgresql&user=vpanel-api'
    else
        dsn=$(secret 'Existing PostgreSQL URL')
        [[ $dsn == postgres://* || $dsn == postgresql://* ]] || fail 'Expected a PostgreSQL URL.'
    fi

    configure_mail
    read -r -p 'Verified sender email: ' address
    [[ $address == ?*@?* ]] || fail 'Enter a sender address.'
    read -r -p 'Sender name [Vertex]: ' sender
    sender=${sender:-Vertex}

    local value
    for value in "$dsn" "$resend" "$address" "$sender" "$smtp_host" "$smtp_username" "$smtp_password"; do
        [[ $value != *"'"* && ! $value =~ [[:cntrl:]] ]] ||
            fail 'Use --config for values containing quotes or control characters.'
    done
    key=$(openssl rand -base64 32)
}

prepare_postgres() {
    if ! command -v psql >/dev/null || ! id postgres >/dev/null 2>&1; then
        command -v apt-get >/dev/null || fail 'Install PostgreSQL first or provide an existing database URL.'
        confirm 'Install PostgreSQL using apt and enable its service?' || fail 'PostgreSQL is required.'
        apt-get update
        apt-get install -y postgresql
        systemctl enable --now postgresql.service
    fi

    local pg=(runuser -u postgres --)
    local taken
    taken=$("${pg[@]}" psql -X -h /var/run/postgresql -d postgres -Atqc \
        "SELECT EXISTS (SELECT FROM pg_roles WHERE rolname = 'vpanel-api')
             OR EXISTS (SELECT FROM pg_database WHERE datname = 'vpanel')") ||
        fail 'Cannot reach local PostgreSQL. Start it or use an existing database URL.'
    [[ $taken == f ]] || fail 'The database or role already exists. Supply its URL instead.'

    "${pg[@]}" createuser -h /var/run/postgresql --no-superuser --no-createdb --no-createrole vpanel-api
    "${pg[@]}" createdb -h /var/run/postgresql --owner=vpanel-api vpanel
}

install_config() {
    install -d -o root -g vpanel-api -m 0750 /etc/vpanel
    if [[ -f $config ]]; then
        printf 'Keeping %s and its encryption keys.\n' "$config"
        chown root:vpanel-api "$config"
        chmod 0640 "$config"
        return
    fi

    local temp
    temp=$(mktemp /etc/vpanel/.env.XXXXXXXX)
    if [[ -n $input ]]; then
        cat -- "$input" > "$temp"
    else
        cat > "$temp" <<ENV
DB_DSN='$dsn'
API_HOST=127.0.0.1:22016
DB_MAX_CONNECTIONS=10
RUST_LOG=vpanel_api=info,tower_http=info
FRONTEND_URL='$origin'
MAIL_PROVIDER='$provider'
RESEND_API_KEY='$resend'
SMTP_HOST='$smtp_host'
SMTP_PORT='$smtp_port'
SMTP_SECURITY='$smtp_security'
SMTP_USERNAME='$smtp_username'
SMTP_PASSWORD='$smtp_password'
EMAIL_FROM_ADDRESS='$address'
EMAIL_FROM_NAME='$sender'
ENCRYPTION_KEYS='1:$key'
ENCRYPTION_ACTIVE_KEY_ID=1
ENV
    fi
    chown root:vpanel-api "$temp"
    chmod 0640 "$temp"
    mv -T "$temp" "$config"
}

install_services() {
    local account unit
    for account in vpanel-api vpanel-web; do
        if ! id "$account" >/dev/null 2>&1; then
            useradd --system --user-group --home-dir /nonexistent --shell /usr/sbin/nologin "$account"
        fi
    done
    install_config

    # Stage the pair together, then switch the current link in one rename.
    install -d -o root -g root -m 0755 "$prefix"
    release=$(mktemp -d "$prefix/release.XXXXXXXX")
    touch "$release/.vpanel-pending"
    install -m 0755 "$bundle/vpanel-api" "$release/vpanel-api"
    cp -a --no-preserve=ownership "$bundle/web" "$release/web"
    chmod -R go-w,a+rX "$release/web"
    install -d -o vpanel-web -g vpanel-web -m 0750 "$release/web/.next/cache"
    chmod 0755 "$release"

    for unit in "${services[@]}"; do
        install -m 0644 "$bundle/deploy/$unit" "$units/$unit"
    done
    ln -s "$release" "$release/active"
    mv -Tf "$release/active" "$prefix/current"
    systemctl daemon-reload
    printf 'Installed %s\n' "$release"
}

prune_releases() {
    local previous=$1 dir newest='' second=''
    local -a candidates=()

    if [[ ! $prefix/current -ef $release ]]; then
        echo 'Current release changed during setup. Skipping cleanup.' >&2
        return
    fi
    if ! rm -- "$release/.vpanel-pending"; then
        echo 'Could not mark the new release ready. Skipping cleanup.' >&2
        return
    fi
    if ! command -v mountpoint >/dev/null; then
        echo 'Cannot check release mount points. Skipping cleanup.' >&2
        return
    fi

    # Older installers used the same directory layout without a pending marker.
    for dir in "$prefix"/release.????????; do
        [[ ${dir##*/} =~ ^release\.[a-zA-Z0-9]{8}$ ]] || continue
        [[ -d $dir && ! -L $dir && -O $dir && ! $dir -ef $release ]] || continue
        mountpoint -q "$dir" && continue
        if [[ -f $dir/.vpanel-pending ]]; then
            candidates+=("$dir")
            continue
        fi
        [[ -f $dir/vpanel-api && -f $dir/web/node && -f $dir/web/server.js ]] || continue
        candidates+=("$dir")

        # Prefer the prior active release, even after a manual rollback.
        if [[ -z $newest || $dir == "$previous" ||
              ( $newest != "$previous" && $dir -nt $newest ) ]]; then
            second=$newest
            newest=$dir
        elif [[ -z $second || $dir -nt $second ]]; then
            second=$dir
        fi
    done

    for dir in "${candidates[@]}"; do
        [[ $dir != "$newest" && $dir != "$second" ]] || continue
        if rm -rf --one-file-system -- "$dir"; then
            printf 'Removed old release %s\n' "$dir"
        else
            printf 'Could not remove old release %s\n' "$dir" >&2
        fi
    done
}

frontend_port() {
    local environment port
    environment=$(systemctl show vpanel-web.service --property=Environment --value)
    [[ $environment =~ (^|[[:space:]])PORT=([0-9]{1,5})($|[[:space:]]) ]] ||
        fail 'Expected PORT in the vpanel-web.service environment.'
    port=${BASH_REMATCH[2]}
    (( 10#$port >= 1 && 10#$port <= 65535 )) || fail 'Invalid frontend port.'
    printf '%s' "$port"
}

start_service() {
    local service=$1 url=$2
    systemctl restart "$service"
    for ((attempt=0; attempt<60; attempt++)); do
        if systemctl is-active --quiet "$service" &&
            curl -qfs --noproxy '*' --max-time 2 "$url" >/dev/null; then
            return
        fi
        sleep 1
    done
    fail "$service did not become ready. Check journalctl -u $service -n 50."
}

main() {
    [[ $EUID == 0 ]] || fail 'Use install.sh to run setup as root.'
    while (( $# )); do
        case $1 in
            --non-interactive) interactive=false ;;
            --config) input=${2:?Expected a configuration file}; shift ;;
            --replace) replace=true ;;
            --no-start) start=false ;;
            *) fail "Unknown option $1." ;;
        esac
        shift
    done

    exec 9>/run/vpanel-install.lock
    flock -n 9 || fail 'Another vPanel installation is in progress.'
    [[ ! -L $prefix && ! -L /etc/vpanel && ! -L $config ]] || fail 'Unexpected symlink in installation paths.'
    local unit previous=''
    for unit in "${services[@]}"; do
        if [[ -e $units/$unit || -L $units/$unit ]]; then
            if [[ -L $units/$unit ]] || ! grep -Fxq '# Managed by the vPanel installer' "$units/$unit"; then
                fail "Refusing to overwrite an unmanaged $unit."
            fi
        fi
    done
    if [[ -e $prefix/current || -L $prefix/current ]]; then
        [[ -L $prefix/current && -f $config ]] || fail 'Restore the original installation and .env before upgrading.'
        previous=$(readlink -f "$prefix/current")
        if ! $replace; then
            $interactive || fail 'Use --update to upgrade.'
            confirm 'Replace both services and keep the existing configuration?' || fail 'Upgrade cancelled.'
        fi
    fi

    if [[ -n $input ]]; then
        [[ ! -e $config ]] || fail "An existing $config will not be overwritten."
        [[ -s $input && -f $input ]] || fail 'Expected a nonempty .env file.'
        input=$(realpath -e -- "$input")
    elif [[ ! -f $config ]]; then
        $interactive || fail 'Provide --config FILE for unattended setup.'
        configure
    fi

    if $interactive; then
        confirm 'Install the API and frontend in /opt/vpanel and register both systemd units?' ||
            fail 'Installation cancelled.'
    fi
    cd /
    if $local_db; then prepare_postgres; fi
    install_services

    if $start; then
        local port
        port=$(frontend_port)
        systemctl enable "${services[@]}"
        start_service vpanel-api.service http://127.0.0.1:22016/v1/ready
        start_service vpanel-web.service "http://127.0.0.1:$port/login"
        prune_releases "$previous"
        printf 'vPanel is ready. API 127.0.0.1:22016, frontend 127.0.0.1:%s.\n' "$port"
    else
        echo 'To start both services, run systemctl enable --now vpanel-api vpanel-web.'
    fi
    echo 'Back up /etc/vpanel/.env securely. It contains the keys for stored vNode credentials.'
    echo 'After verifying your account, run as root:'
    echo '  cd /etc/vpanel && runuser -u vpanel-api -- /opt/vpanel/current/vpanel-api --bootstrap-owner you@example.com'
}

main "$@"
