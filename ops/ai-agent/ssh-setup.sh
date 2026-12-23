#!/usr/bin/env bash
# Same SSH setup as the Linux engine deploy: writes ~/.ssh/config with host "vm".
set -euo pipefail
: "${VM_HOST:?Add VM_HOST}" "${VM_USER:?Add VM_USER}" "${VM_SSH_KEY:?Add VM_SSH_KEY}"
install -m 700 -d ~/.ssh
printf '%s\n' "$VM_SSH_KEY" > ~/.ssh/vm_key
chmod 600 ~/.ssh/vm_key
PORT=${VM_SSH_PORT:-22}
if [[ -n "${VM_SSH_KNOWN_HOSTS:-}" ]]; then
  printf '%s\n' "$VM_SSH_KNOWN_HOSTS" > ~/.ssh/known_hosts
else
  echo "::warning::VM_SSH_KNOWN_HOSTS is not set, so the VM's host key is trusted on first use."
  ssh-keyscan -p "$PORT" "$VM_HOST" > ~/.ssh/known_hosts 2>/dev/null
fi
cat > ~/.ssh/config <<CFG
Host vm
  HostName $VM_HOST
  User $VM_USER
  Port $PORT
  IdentityFile ~/.ssh/vm_key
  StrictHostKeyChecking yes
  ServerAliveInterval 30
CFG
if [[ "$VM_USER" == "root" ]]; then echo "SUDO=" >> "$GITHUB_ENV"; else echo "SUDO=sudo -n" >> "$GITHUB_ENV"; fi
ssh vm true
