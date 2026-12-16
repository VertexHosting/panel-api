#!/usr/bin/env bash
set -euo pipefail

api_repo=VertexHosting/panel-api
web_repo=VertexHosting/panel-frontend
version='nightly'
private=false
unattended=false
update=false
options=()

fail() { printf 'vPanel installation failed. %s\n' "$*" >&2; exit 1; }

usage() {
    cat <<'HELP'
Usage: bash install.sh [options]

Install or update the vPanel API (22016) and frontend (22017) on Linux with systemd.
After both services pass their checks, keep the active release and two rollbacks.
  --nightly, --main     Latest public development builds from both main branches
  --stable              Latest matching stable release
  --version vX.Y.Z      Install matching releases by tag
  --private             Download releases using your GitHub CLI credentials
  --config FILE         Supply a complete API .env for a new installation
  --non-interactive     Skip prompts, requires --config or an existing .env
  --update              Upgrade an existing installation, preserving /etc/vpanel/.env
  --replace             Skip the replacement prompt on an existing installation
  --no-start            Leave service enablement and runtime unchanged
HELP
}

release_file() {
    local repo=$1 file=$2 code
    local path=latest/download tags=()
    if [[ -n $version ]]; then
        path="download/$version"
        tags+=("$version")
    fi

    if ! $private; then
        code=$(curl -qsSL --proto '=https' --proto-redir '=https' --retry 3 --connect-timeout 15 \
            "https://github.com/$repo/releases/$path/$file" -o "$work/$file" -w '%{http_code}') ||
            fail "Could not reach GitHub for $file."
        case $code in
            200) return ;;
            403|404) fail "No public ${version:-stable} release asset $file for $repo. Check the release or retry after publishing." ;;
            *) fail "GitHub returned HTTP $code for $file." ;;
        esac
    fi

    command -v gh >/dev/null || fail "No accessible release for $repo. For private access run gh auth login."
    gh release download "${tags[@]}" --repo "$repo" --pattern "$file" --output "$work/$file" --clobber ||
        fail "Cannot download $file from $repo. Check gh auth status and the release tag."
}

download() {
    local repo=$1 name=$2 archive="$2.tar.gz" checksum
    printf 'Downloading %s from %s\n' "$name" "$repo"
    release_file "$repo" "$archive.sha256"
    release_file "$repo" "$archive"

    checksum=$(awk -v name="$archive" '$2 == name {print $1}' "$work/$archive.sha256")
    [[ $checksum =~ ^[0-9a-f]{64}$ ]] || fail "Missing or invalid checksum for $archive."
    (cd "$work" && printf '%s  %s\n' "$checksum" "$archive" | sha256sum -c -) ||
        fail "Verification failed for $archive. Nothing was installed."
}

stage_panel() {
    local arch=$1
    if [[ -z $version ]]; then
        release_file "$api_repo" VERSION
        version=$(<"$work/VERSION")
        [[ $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail 'Invalid stable release version.'
    fi
    [[ $version == nightly || $version =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail 'Expected nightly or a version like v0.1.0.'
    printf 'Installing vPanel %s\n' "$version"
    download "$api_repo" "vpanel-api-linux-$arch"
    download "$web_repo" "vpanel-web-linux-$arch"
    unset GH_TOKEN GITHUB_TOKEN

    tar -xzf "$work/vpanel-api-linux-$arch.tar.gz" -C "$work" --no-same-owner vpanel-api deploy
    tar -xzf "$work/vpanel-web-linux-$arch.tar.gz" -C "$work" --no-same-owner web
    "$work/vpanel-api" --help >/dev/null || fail 'Check glibc and temporary directory execution permissions.'
    "$work/web/node" --check "$work/web/server.js" || fail 'Cannot run the bundled frontend.'
}

main() {
    local arch tool root=()
    while (( $# )); do
        case $1 in
            --help|-h) usage; return ;;
            --private) private=true ;;
            --main|--nightly) version=nightly ;;
            --stable) version='' ;;
            --version) version=${2:?Expected a release tag}; shift ;;
            --non-interactive) unattended=true; options+=("$1") ;;
            --config) options+=("$1" "${2:?Expected a configuration file}"); shift ;;
            --update) update=true; options+=(--replace) ;;
            --replace|--no-start) options+=("$1") ;;
            *) fail "Unknown option $1. See --help." ;;
        esac
        shift
    done

    [[ $(uname -s) == Linux && -d /run/systemd/system ]] || fail 'Use a Linux host running systemd.'
    if $update && [[ ! -L /opt/vpanel/current ]]; then
        fail 'No installed vPanel release found. Omit --update for a fresh install.'
    fi
    case $(uname -m) in
        x86_64|amd64) arch=amd64 ;;
        aarch64|arm64) arch=arm64 ;;
        *) fail "Unsupported CPU $(uname -m). Use amd64 or arm64." ;;
    esac
    if (( EUID != 0 )); then
        command -v sudo >/dev/null || fail 'Install sudo or run as root.'
        root=(sudo)
        if $unattended; then root+=(-n); fi
    fi
    for tool in curl tar sha256sum awk systemctl flock; do
        command -v "$tool" >/dev/null || fail "Missing required command $tool."
    done

    work=$(mktemp -d)
    trap 'rm -rf -- "$work"' EXIT
    stage_panel "$arch"

    if $unattended; then
        "${root[@]}" bash "$work/deploy/setup.sh" "${options[@]}" </dev/null
    else
        { exec 3<>/dev/tty; } 2>/dev/null || fail 'Use a terminal or pass --non-interactive.'
        "${root[@]}" bash "$work/deploy/setup.sh" "${options[@]}" <&3
    fi
}

main "$@"
