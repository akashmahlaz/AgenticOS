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

## Connect GitHub button (GitHub App)

The installer reuses the GitHub App that aos made on this VM (its
`/var/lib/agenticos/github.json`), so there is nothing to create. That app
needs one addition on GitHub for sign-in: on the app's settings page add the
Callback URL `https://<preview host>/auth/oauth/github/callback`. To let other
people install it, use "Make public" under the app's Advanced settings.

To use a separate app instead, set the five secrets below; they win over
the aos app.


1. GitHub > Settings > Developer settings > GitHub Apps > New GitHub App.
2. Name it (for example Operon), Homepage URL: the preview address.
   Callback URL: `https://<preview host>/auth/oauth/github/callback`.
3. Tick "Request user authorization (OAuth) during installation". Untick
   webhook "Active".
4. Repository permissions: Contents read and write, Pull requests read and
   write (Metadata read-only is added for you).
5. Where can it be installed: "Any account" if other people will sign up.
6. Create it. On its page note the App ID and the name in its public URL
   (github.com/apps/<slug>), copy the Client ID, generate a client secret,
   and generate a private key (a .pem file downloads).
7. In this repository: Settings > Secrets and variables > Actions, add
   `OPERON_GITHUB_APP_ID`, `OPERON_GITHUB_APP_SLUG`,
   `OPERON_GITHUB_CLIENT_ID`, `OPERON_GITHUB_CLIENT_SECRET`, and
   `OPERON_GITHUB_APP_PRIVATE_KEY` (paste the whole .pem file), then run
   "Deploy AI-Agent preview" again.
