#!/usr/bin/env bash
# Produce one standalone Bash script. Reuse the same download, checksum and
# local database helpers as the ordinary vPanel installer.
set -euo pipefail
cd "$(dirname "$0")/.."
printf '%s\n' '#!/usr/bin/env bash' 'set +x' 'set -euo pipefail'
sed -n '/^api_repo=/,/^private=/p; /^release_file() {/,/^}/p; /^download() {/,/^}/p; /^stage_panel() {/,/^}/p' install.sh
sed -n '/^prepare_postgres() {/,/^}/p' deploy/setup.sh
cat installer/prompts.sh installer/panel.sh installer/node.sh installer/guide.sh
