#!/usr/bin/env bash
# Run on the VM as root: install or update the AI-Agent (Operon) preview from a
# release tarball next to Postgres, as its own systemd service on 127.0.0.1.
# It lives beside agenticd and does not touch it.
# Usage: bash vm-install.sh /tmp/operon.tgz https://ai-agent.example.com
set -euo pipefail
TARBALL=${1:?tarball path}
PUBLIC_URL=${2:?public https URL}
PORT=${OPERON_PORT:-8090}
APP=/opt/operon
DATA=/var/lib/operon
ENV_FILE=/etc/operon/operon.env

export DEBIAN_FRONTEND=noninteractive
# postgresql for data, git to clone and push repos, bubblewrap to sandbox
# the agent's shell commands.
if ! command -v psql >/dev/null || ! command -v pg_lsclusters >/dev/null \
  || ! command -v git >/dev/null || ! command -v bwrap >/dev/null; then
  apt-get update -q
  apt-get install -yq postgresql git bubblewrap
fi
systemctl enable --now postgresql >/dev/null

id operon >/dev/null 2>&1 || useradd --system --home "$DATA" --shell /usr/sbin/nologin operon
install -d -o operon -g operon -m 0750 "$DATA" "$DATA/workspaces" "$DATA/local_uploads"
install -d -m 0750 -g operon /etc/operon

# Database and secrets are created once and kept across deploys.
if [[ ! -f "$ENV_FILE" ]]; then
  DB_PASS=$(head -c 32 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 32)
  JWT=$(head -c 48 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 48)
  sudo -u postgres psql -v ON_ERROR_STOP=1 -q <<SQL
DO \$\$ BEGIN
  IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'operon') THEN
    CREATE ROLE operon LOGIN PASSWORD '$DB_PASS';
  ELSE
    ALTER ROLE operon PASSWORD '$DB_PASS';
  END IF;
END \$\$;
SQL
  sudo -u postgres psql -tAc "SELECT 1 FROM pg_database WHERE datname='operon'" | grep -q 1 \
    || sudo -u postgres createdb -O operon operon
  umask 027
  cat > "$ENV_FILE" <<ENV
DATABASE_URL=postgres://operon:$DB_PASS@127.0.0.1:5432/operon
OPERON_JWT_SECRET=$JWT
ENV
  chgrp operon "$ENV_FILE"
fi

# Settings that may change per deploy live in a second file.
cat > /etc/operon/deploy.env <<ENV
OPERON_API_BIND=127.0.0.1:$PORT
OPERON_WEB_DIR=$APP/web
OPERON_WEB_ORIGIN=$PUBLIC_URL
OPERON_PUBLIC_URL=$PUBLIC_URL
OPERON_OAUTH_REDIRECT_BASE=$PUBLIC_URL
OPERON_COOKIE_SECURE=true
OPERON_MIGRATE=1
OPERON_WORKSPACE_ROOT=$DATA/workspaces
RUST_LOG=info
ENV
chgrp operon /etc/operon/deploy.env && chmod 0640 /etc/operon/deploy.env

# Unpack into a fresh folder, then swap, so a failed unpack leaves the old build.
NEW=$(mktemp -d /opt/operon.new.XXXXXX)
tar -xzf "$TARBALL" -C "$NEW"
chmod 0755 "$NEW" "$NEW/server"
rm -rf "$APP.old"; [[ -d "$APP" ]] && mv "$APP" "$APP.old"
mv "$NEW" "$APP"

cat > /etc/systemd/system/operon.service <<UNIT
[Unit]
Description=AI-Agent (Operon) preview
After=network-online.target postgresql.service
Wants=network-online.target postgresql.service

[Service]
User=operon
Group=operon
EnvironmentFile=$ENV_FILE
EnvironmentFile=/etc/operon/deploy.env
# Optional: GITHUB_CLIENT_ID and GITHUB_CLIENT_SECRET for the Connect GitHub
# button, written by the deploy workflow when those secrets are set.
EnvironmentFile=-/etc/operon/github.env
WorkingDirectory=$DATA
ExecStart=$APP/server
Restart=on-failure
RestartSec=2
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
ReadWritePaths=$DATA
MemoryMax=1G
# Agent commands run as child processes in the sandbox. Cap how many there
# can be, and keep the server itself last in line if memory runs out.
TasksMax=512
OOMScoreAdjust=-500

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable operon.service >/dev/null
systemctl restart operon.service

for _ in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:$PORT/healthz" >/dev/null; then
    echo "operon answers on 127.0.0.1:$PORT"
    echo "readiness: $(curl -fsS "http://127.0.0.1:$PORT/readyz" || echo unavailable)"
    rm -rf "$APP.old" "$TARBALL"
    exit 0
  fi
  sleep 1
done
journalctl -u operon.service --no-pager -n 40 >&2
echo "operon did not start" >&2
exit 1
