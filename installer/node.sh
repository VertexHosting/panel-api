
valid_database_path() { absolute_path "/${1#/}"; }
valid_quota() { [[ $1 =~ ^[1-9][0-9]{0,8}$ ]]; }

node_settings() {
    local default_dir=/opt/vnode default_pool=vnode
    local unit=/etc/systemd/system/vnode.service
    step 'vNode' 'Run instances on this host'
    echo '  Use latest for stable, nightly for development builds or enter a release tag.'
    ask 'vNode version' latest node_version 'Use latest, nightly or a tag like v0.1.4.'
    node_tag=$REPLY
    if [[ -f $unit ]]; then
        grep -Fxq '# Managed by the vNode installer' "$unit" || fail 'The existing vNode unit is unmanaged.'
        default_dir=$(sed -n 's/^WorkingDirectory=//p' "$unit")
    fi
    ask 'Installation directory' "$default_dir" absolute_path 'Enter a dedicated absolute path without spaces.'
    node_dir=$REPLY
    [[ ! -f $unit || $node_dir == "$default_dir" ]] || fail 'Update vNode in its original directory.'
    node_args=(--non-interactive --dir "$node_dir")
    if [[ -f $unit || -e $node_dir/vnode ]]; then
        node_mode=update
        echo '  Keeping your existing vNode configuration, database and API token.'
        node_args+=(--replace)
        return
    fi

    node_mode=new
    echo '  Keep loopback for a local panel or HTTPS proxy. Use a private IP for a VPN.'
    ask 'API listen IP (IPv4 or IPv6)' 127.0.0.1 node_ip 'Use a loopback or private IP, without a port.'
    node_host=$REPLY
    if [[ $node_host == *:* ]]; then node_host="[$node_host]"; fi
    ask 'API port' 22014 node_port 'Use an available port from 1 to 65535. vPanel uses 22016 and 22017.'
    node_host="$node_host:$((10#$REPLY))"
    ask 'Database file' db/vnode.db valid_database_path 'Enter a relative or absolute file path.'
    node_database=$REPLY
    node_args+=(--api-host "$node_host" --db-dsn "$node_database")
    ask 'Incus socket' /var/lib/incus/unix.socket absolute_path 'Enter the absolute path to the socket.'
    socket=$REPLY
    node_args+=(--incus-socket "$socket")

    step 'Storage' 'Where should instances live?'
    echo '  A fresh default Incus setup provides a pool called default.'
    choose 'Storage' 1 'Use an existing pool' 'New directory' 'New directory with quotas' 'LVM' 'ZFS'
    case $REPLY in
        1) storage=existing; default_pool=default ;;
        2) storage=dir ;;
        3) storage='quota-dir' ;;
        4) storage=lvm ;;
        5) storage=zfs ;;
    esac
    ask 'Storage pool name' "$default_pool" valid_name 'Use letters, numbers, underscores, dots or dashes.'
    pool=$REPLY
    node_args+=(--storage "$storage" --pool "$pool")
    if [[ $storage == dir || $storage == quota-dir ]]; then
        ask 'Dedicated storage directory' "$node_dir/instances" absolute_path 'Enter an absolute path without spaces.'
        storage_source=$REPLY
        node_args+=(--storage-source "$storage_source")
        if [[ $storage == quota-dir ]]; then
            ask 'Quota filesystem size in GiB' 20 valid_quota 'Enter a positive number of GiB.'
            quota=$REPLY
            node_args+=(--quota-size-gib "$quota")
        fi
    elif [[ $storage == lvm ]] && confirm 'Use thin provisioning?'; then
        thin=true
        node_args+=(--lvm-thin)
    fi
}

node_version() { [[ $1 == latest || $1 == nightly ]] || valid_tag "$1"; }
node_port() {
    valid_port "$1" || return 1
    ! $panel || (( 10#$1 != 22016 && 10#$1 != 22017 ))
}
node_ip() {
    valid_ip "$1" && python3 - "$1" <<'PY'
import ipaddress as ip
import sys
addr = ip.ip_address(sys.argv[1])
networks = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "100.64.0.0/10", "fc00::/7"]
sys.exit(0 if addr.is_loopback or any(addr in ip.ip_network(net) for net in networks) else 1)
PY
}

stage_node() {
    local version='' repo=VertexHosting/vNode archive="vnode-linux-$arch.tar.gz" checksum
    if [[ $node_tag != latest ]]; then version=$node_tag; fi
    printf 'Downloading vNode %s for %s\n' "$node_tag" "$arch"
    release_file "$repo" SHA256SUMS
    release_file "$repo" "$archive"
    checksum=$(awk -v name="$archive" '$2 == name {print $1}' "$work/SHA256SUMS")
    [[ $checksum =~ ^[0-9a-f]{64}$ ]] || fail "Missing or invalid checksum for $archive."
    (cd "$work" && printf '%s  %s\n' "$checksum" "$archive" | sha256sum -c -) ||
        fail 'vNode verification failed. Nothing was installed.'
    tar -xzf "$work/$archive" -C "$work" --no-same-owner vnode vnode-agent
    (unset GH_TOKEN GITHUB_TOKEN; "$work/vnode" help >/dev/null) ||
        fail 'Cannot run vNode. Check glibc and temporary directory execution permissions.'
}

prepare_node() {
    local pools
    if [[ $node_mode == update ]]; then
        "${root[@]}" test -s "$node_dir/.env" || fail 'Restore the original vNode .env before updating.'
        return
    fi
    if "${root[@]}" test -e "$node_dir/.env"; then
        fail 'Found an existing vNode configuration. Restore the original installation before updating.'
    fi
    if ! "${root[@]}" test -S "$socket"; then
        [[ $socket == /var/lib/incus/unix.socket ]] || fail 'Start Incus and check the socket path.'
        if ! command -v incus >/dev/null; then
            command -v apt-get >/dev/null || fail 'Install Incus before running setup.'
            confirm 'Install Incus with APT?' y || fail 'Install Incus before continuing.'
            "${root[@]}" apt-get update
            "${root[@]}" apt-get install -y incus
        fi
        confirm 'Enable and start the Incus service?' y || fail 'Start Incus before continuing.'
        "${root[@]}" systemctl enable --now incus.service
        "${root[@]}" incus admin waitready --timeout 60
    fi
    if [[ $storage == existing && $socket == /var/lib/incus/unix.socket ]] && command -v incus >/dev/null; then
        pools=$("${root[@]}" incus storage list local: --format csv -c n)
        if [[ -z $pools && $pool == default ]] && confirm 'No pools found. Initialize Incus with default storage and networking?' y; then
            "${root[@]}" incus admin init --auto
            pools=$("${root[@]}" incus storage list local: --format csv -c n)
        fi
        grep -Fxq -- "$pool" <<<"$pools" || fail "Pool $pool was not found. Available pools: ${pools:-none}"
    fi
}

install_node() {
    if ! $start; then node_args+=(--no-start); fi
    "${root[@]}" "$work/vnode" install "${node_args[@]}" </dev/null
    if $start && [[ $node_mode == new ]]; then
        local attempt
        for ((attempt=0; attempt<90; attempt++)); do
            if systemctl is-active --quiet vnode.service &&
                curl -qgfs --noproxy '*' --max-time 2 "http://$node_host/" >/dev/null; then
                echo '  vNode is ready.'
                return
            fi
            sleep 1
        done
        fail 'vNode did not answer. Check sudo journalctl -u vnode -n 50.'
    fi
}
