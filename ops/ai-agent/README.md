# AI-Agent preview on the AgenticOS VM

`.github/workflows/deploy-ai-agent.yml` builds the AI-Agent app
(akashmahlaz/AI-Agent: Rust server + TanStack Start web app) and runs it on the
same VM as the Linux engine, without touching the engine:

- service `operon` on `127.0.0.1:8090`, user `operon`, data in `/var/lib/operon`
- its own Postgres database `operon` (password and JWT secret are generated on
  the VM once, in `/etc/operon/operon.env`, mode 0640)
- served on `https://ai-agent.<your zone>` through the existing AgenticOS
  Cloudflare Tunnel; the engine's own hostname is left as it is

Run it from **Actions → Deploy AI-Agent preview → Run workflow**. It uses the
secrets the Linux engine deploy already has. Shell tools in the app stay off
(`OPERON_HOST_EXEC` unset), so the agent can't run commands on this VM.

Remove it: `sudo systemctl disable --now operon && sudo rm -rf /opt/operon /etc/operon /var/lib/operon`
and delete the `ai-agent` DNS record and tunnel hostname in Cloudflare.

## Connect GitHub button (optional)

Without these secrets the chat's Connect GitHub button asks for a pasted
token. With them it sends people to GitHub to approve access instead.

1. GitHub > Settings > Developer settings > GitHub Apps > New GitHub App.
2. Homepage URL: the preview address. Callback URL:
   `https://<preview host>/auth/oauth/github/callback`.
3. Untick "Expire user authorization tokens" (the server does not refresh
   tokens yet). Untick webhook "Active".
4. Repository permissions: Contents read and write, Pull requests read and
   write (Metadata read-only is added for you).
5. Create the app, install it on the repos you want, then on the app's page
   copy the Client ID and generate a client secret.
6. In this repository: Settings > Secrets and variables > Actions, add
   `OPERON_GITHUB_CLIENT_ID` and `OPERON_GITHUB_CLIENT_SECRET`, then run
   "Deploy AI-Agent preview" again.
