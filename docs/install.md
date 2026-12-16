# Install vPanel

Use Ubuntu 24.04 or a compatible Linux system with systemd on amd64 or arm64.
The installer uses Bash, curl, tar, sha256sum, awk, flock, OpenSSL and sudo.
The frontend package includes Node.js. Both services run under separate system
accounts. The installer leaves your web server, TLS and firewall settings alone.

## Install from main

Run `gh auth login` as your normal user. Your GitHub account needs permission to
read Actions artifacts in both `VertexHosting/panel-api` and
`VertexHosting/panel-frontend`. From a checkout of the API, run
`bash install.sh --main`. To download the script without a checkout, use

```sh
gh api -H 'Accept: application/vnd.github.raw+json' \
    'repos/VertexHosting/panel-api/contents/install.sh?ref=main' > install.sh
bash install.sh --main
```

This checks the newest push build on each main branch and stops if either build
hasn't succeeded. Artifacts expire after seven days. The two branches advance
independently. Use a matching release pair for long-lived deployments.

## First setup

1. Enter the public HTTPS origin of the panel, such as `https://panel.example.com`.
2. Choose a new local PostgreSQL database or supply a PostgreSQL URL. The local
   option uses the default Unix socket and peer authentication for the
   `vpanel-api` role. It offers to install PostgreSQL through APT if missing.
   It won't reuse an existing `vpanel` database or `vpanel-api` role. For an
   existing installation, use `--config` with its original encryption keys.
3. Choose Resend or SMTP, enter the [mail settings](auth.md#configuration)
   and supply an authorized sender address. The installer generates
   a random encryption key for a new panel. Back up `/etc/vpanel/.env` securely
   along with your database. Losing the keys prevents access to stored vNode and mail credentials.
4. Confirm installation. The API applies migrations automatically. The installer
   checks API readiness and the frontend login page on loopback.

The packaged frontend sends API requests to the same origin. Your HTTPS endpoint
must route `/v1/*` (including WebSocket upgrades) to `127.0.0.1:22016` without
stripping the prefix and all other paths to `127.0.0.1:22017`.

Register and verify your account, then grant ownership on the host as root.

```sh
cd /etc/vpanel
runuser -u vpanel-api -- /opt/vpanel/current/vpanel-api --bootstrap-owner you@example.com
```

## Changing the frontend address or sender

On the first start after installing or upgrading, the API copies the frontend URL,
sender and provider settings into PostgreSQL once. Existing Resend installations
keep their active provider. After every replica has upgraded, you can remove
the initial mail and frontend variables from the environment. Keep the same
encryption keyring on every API host.

Use **Administration → Panel config → Email and frontend** to make changes.
Set up DNS, TLS and the proxy before switching origins. If you enter the wrong
address, run this on one API host as root with the correct URL.

```sh
cd /etc/vpanel
runuser -u vpanel-api -- /opt/vpanel/current/vpanel-api --set-frontend-url https://panel.example.com/
```

The command updates the shared database immediately. Reopen the panel at the corrected address.

## Upgrades and unattended setup

Use the same installer to update both services. The `--update` flag requires
an existing install and keeps its configuration and encryption keys. The
older `--replace` option still works. If your proxy points to the old frontend
port 3000, change its upstream to 22017 or keep your port with a systemd
drop-in setting `Environment=PORT=3000` under `[Service]` for `vpanel-web`.
The installer reads the service's configured port for the login check.

```sh
bash install.sh --main --update
sudo systemctl status vpanel-api vpanel-web
sudo journalctl -u vpanel-api -u vpanel-web -n 50
```

Back up PostgreSQL before upgrading. Each install stages both packages under
`/opt/vpanel` and switches `current` to the new directory. Once the API readiness
and frontend login checks pass, the installer keeps the active release and up
to two earlier releases for rollback. It removes older installer releases,
including those accumulated before automatic cleanup was introduced.

Failed upgrades and `--no-start` skip cleanup. The next successful upgrade
can remove these unverified releases without using either rollback slot.
Keep anything you want to archive outside `/opt/vpanel/release.*`. Switching
releases does not undo database migrations. Use systemd drop-ins for local
service overrides.

For unattended first setup, prepare a protected copy of [.env.example](../.env.example)
with the existing database URL, HTTPS frontend origin, mail settings and keyring.
Use the default API listen address for the readiness check.

```sh
bash install.sh --main --non-interactive --config /secure/vpanel.env
bash install.sh --main --non-interactive --update
```

Unattended mode needs root or passwordless sudo. Upgrades preserve the installed
configuration. Add `--no-start` to defer service enablement and startup. Restart
both services explicitly when ready to activate a deferred upgrade.

## Releases

Publish the same `vMAJOR.MINOR.PATCH` tag in the frontend repository first and
then the API repository. Wait for the frontend release to finish before publishing
the API tag. Each workflow publishes both CPU architectures and checksums to its
own repository. The API release includes a version-pinned installer.

Run `bash install.sh` from the API checkout for the latest stable pair or
`bash install.sh --version v0.1.0` for a specific pair. Use `--private` to go
straight to GitHub CLI authentication. The installer verifies both SHA-256
checksums before setup. Trust the publishing repositories as you would the installer.
