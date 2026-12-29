# noroshi

**Forward alert emails to the chat apps you actually look at.**

Security plugins, cron jobs, and hosting panels love to send alerts by email — and email is exactly where alerts go to be ignored. noroshi picks those messages up and relays them to Slack, Discord, or any webhook, within seconds. Microsoft Teams, Google Chat and Telegram are implemented too, but not yet tried against the real services. (*Noroshi*, 狼煙, is Japanese for a signal fire: the beacon lit on a hilltop to warn the next one down the line.)

> **Status:** early. The IMAP watcher (`noroshi`) works and is released from v0.1, the WordPress plugin (`noroshi-wp`) from wp-v0.1.0 (in the [WordPress.org plugin directory](https://wordpress.org/plugins/noroshi/) from 0.1.2), `@noroshi/core` on npm and `noroshi-emdash` in the EmDash plugin registry from 0.1.0. See [docs/roadmap.md](docs/roadmap.md).

A Wordfence alert, forwarded to Slack and to Discord:

<img src="images/notification-slack.png" alt="A noroshi notification in Slack: the mail's subject as the title, its body, and the From and To addresses" width="420"> <img src="images/notification-discord.png" alt="The same notification in Discord, as an embed with From and To fields" width="372">

## The family

noroshi is one repository with one configuration model and several front ends, each fitting a different place an alert email can be caught.

| Component | Path | Language | Catches mail by | Status |
|---|---|---|---|---|
| `noroshi` | [crates/noroshi](crates/noroshi) | Rust | Watching any mailbox over IMAP IDLE | v0.4 |
| `noroshi-core` | [crates/noroshi-core](crates/noroshi-core) | Rust | — (library: send to a chat app from your own code) | by git revision |
| `noroshi-wp` | [wp/noroshi](wp/noroshi) | PHP | Hooking WordPress `wp_mail` | wp-v0.2.0 |
| `@noroshi/core` | [packages/core](packages/core) | TypeScript | — (library: call `notify()` yourself, e.g. from Astro) | [npm](https://www.npmjs.com/package/@noroshi/core) 0.1.1 |
| `noroshi-emdash` | [packages/emdash](packages/emdash) | TypeScript | Hooking EmDash `email:afterSend` | [registry](https://plugins.emdashcms.com/plugins/@otaqq.bsky.social/noroshi) 0.2.0 |

```mermaid
flowchart LR
    subgraph sources["Where the alert email is caught"]
        imap["Mailbox (IMAP IDLE)<br/>noroshi"]
        wp["WordPress wp_mail<br/>noroshi-wp"]
        em["EmDash email hooks<br/>noroshi-emdash"]
        app["Your own code<br/>@noroshi/core"]
    end
    rules{"rules<br/>(from / to / subject match)"}
    subgraph targets["Notifiers"]
        slack[Slack]
        discord[Discord]
        teams[Teams]
        gchat[Google Chat]
        tg[Telegram]
        hook[Generic webhook]
    end
    imap --> rules
    wp --> rules
    em --> rules
    app --> rules
    rules --> slack & discord & teams & gchat & tg & hook
```

All components read the same configuration model — see [docs/config.md](docs/config.md).

## Running the watcher

Get a static Linux binary (x86_64 or aarch64) from [GitHub Releases](https://github.com/otaqq/noroshi/releases); each archive also holds the systemd unit and the example configuration. Check it against `SHA256SUMS`:

```bash
v=v0.4.0 t=x86_64-unknown-linux-musl   # or aarch64-unknown-linux-musl
curl -fsSLO https://github.com/otaqq/noroshi/releases/download/$v/noroshi-$v-$t.tar.gz
curl -fsSLO https://github.com/otaqq/noroshi/releases/download/$v/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS && tar -xzf noroshi-$v-$t.tar.gz && cd noroshi-$v-$t
```

The container image is `ghcr.io/otaqq/noroshi` (linux/amd64 and linux/arm64). To build from source instead: `cargo build --release -p noroshi` (the binary lands in `target/release/noroshi`), or `docker build -f crates/noroshi/Dockerfile -t ghcr.io/otaqq/noroshi:0.2 .` from the repository root.

1. Write the configuration, starting from [crates/noroshi/deploy/config.example.toml](crates/noroshi/deploy/config.example.toml); every field is in [docs/config.md](docs/config.md). Keep secrets out of it: use `*_env` fields, or [`*_file`](docs/config.md#secrets-in-files-watcher-only) ones.
2. For `*_env`, put the secrets in an environment file, one `NAME=value` per line. Do not add a comment after a value: systemd reads it as part of the value.
3. Check: `noroshi check` logs in to every mailbox read-only and reports problems; `noroshi send --notifier NAME --title test` posts one test message.

### systemd

```bash
sudo install -m 755 noroshi /usr/local/bin/noroshi
sudo install -d /etc/noroshi
sudo install -m 644 config.toml /etc/noroshi/config.toml
sudo install -m 600 noroshi.env /etc/noroshi/noroshi.env
sudo install -m 644 noroshi.service /etc/systemd/system/noroshi.service
sudo systemctl daemon-reload
sudo systemd-run --quiet --pipe --wait --collect -p DynamicUser=yes -p StateDirectory=noroshi \
  -p EnvironmentFile=/etc/noroshi/noroshi.env -E NOROSHI_CONFIG=/etc/noroshi/config.toml /usr/local/bin/noroshi check
sudo systemctl enable --now noroshi
journalctl -u noroshi -f
```

The service runs as a throwaway user (`DynamicUser=yes`) with its state in `/var/lib/noroshi`, so the configuration must be world-readable and the secrets live only in the environment file, which systemd reads as root. An invalid configuration (exit status 2) is not restarted.

With the example's `[web]` section, the status page is at http://127.0.0.1:7878/ (see [docs/design.md](docs/design.md)). A saved change of `config.toml` is applied within a few seconds, without dropping the connections of unchanged mailboxes (`sudo systemctl reload noroshi` does it at once); an invalid file is logged, shown on the status page, and the running configuration kept. A changed secret in the environment file needs `sudo systemctl restart noroshi`. For secrets in files, see the comment on `LoadCredential=` in the unit.

### Docker Compose

```bash
cd crates/noroshi/deploy/compose
mkdir config
sed 's/127.0.0.1:7878/0.0.0.0:7878/' ../config.example.toml > config/config.toml   # then edit
cp .env.example .env                          # then fill in
docker compose up -d
docker compose exec noroshi /usr/local/bin/noroshi check
docker compose logs -f
```

The image holds only the static binary (no shell) and runs as UID 65532; the state is kept in the `state` volume. In the container the status page listens on `0.0.0.0:7878`, and Compose publishes it on the host's loopback only: http://127.0.0.1:7878/. The health check runs `noroshi healthcheck`, so keep the `[web]` section. A saved change of `config/config.toml` is applied within a few seconds (`docker compose kill -s HUP noroshi` does it at once); a mistake in it shows on the status page. A changed `.env` needs `docker compose up -d`; to avoid that, put a secret in a file in `config/` and name it with `url_file = "slack_url"` or `password_file`. UID 65532 must be able to read that file (see [docs/config.md](docs/config.md#secrets-in-files-watcher-only)). The directory is mounted rather than the file because editors replace the file on save, and a single-file mount keeps showing the old one.

### Kubernetes (Helm)

The chart is published with the watcher. Write the configuration without `[state]` and `[web]` (remove the example's `[web]` section), which the chart sets, and put the secrets in a Secret:

```bash
kubectl create secret generic noroshi-secrets \
  --from-literal=NOROSHI_ALERTS_PASSWORD='…' --from-literal=NOROSHI_SLACK_URL='…'
helm install noroshi oci://ghcr.io/otaqq/charts/noroshi --version 0.4.0 \
  --set-file config=config.toml --set envFromSecret=noroshi-secrets
kubectl port-forward deploy/noroshi 7878   # the status page: http://localhost:7878/
```

It runs one Pod (`Recreate`), keeps the state on a small PVC, restarts the Pod when the configuration changes, and checks it with `noroshi healthcheck`. See `values.yaml` for the rest.

### Footprint

The release profile in `Cargo.toml` favours size (`opt-level = "s"`, LTO, one codegen unit, stripped). Measured with Rust 1.99 on x86_64 Linux with 8 CPUs, watching a Gmail inbox over IMAP IDLE with the status page on, 20 seconds after start (`VmRSS` in `/proc/<pid>/status`):

| | static musl (container image) | glibc |
|---|---|---|
| Binary | 5.7 MB | 5.6 MB |
| Resident memory, 1 mailbox | 7.3 MB | 9.2 MB |
| Resident memory, 5 mailboxes | 7.7 MB | 9.7 MB |

The container image is 5.7 MB. The async runtime starts one worker thread per CPU, and handling a message briefly holds up to 1 MiB of it.

## Documentation

- [docs/design.md](docs/design.md) — goals, non-goals, architecture, and the decisions behind them
- [docs/config.md](docs/config.md) — the shared configuration spec (notifiers and rules)
- [docs/notifiers.md](docs/notifiers.md) — how each chat app is addressed, and [how to get a Slack or Discord webhook URL](docs/notifiers.md#getting-a-webhook-url)
- [docs/development.md](docs/development.md) — toolchain, repository layout, release tags
- [docs/roadmap.md](docs/roadmap.md) — what is done and what is next

## License

Apache License 2.0, except where a component says otherwise. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

| Component | License |
|---|---|
| `noroshi` | Apache-2.0 |
| `noroshi-core` ([crates/noroshi-core](crates/noroshi-core)) | MIT ([LICENSE-MIT](crates/noroshi-core/LICENSE-MIT)) or Apache-2.0 ([LICENSE-APACHE](crates/noroshi-core/LICENSE-APACHE)), at your option |
| `@noroshi/core` ([packages/core](packages/core)) | MIT ([packages/core/LICENSE](packages/core/LICENSE)) |
| `noroshi-emdash` ([packages/emdash](packages/emdash)) | MIT ([packages/emdash/LICENSE](packages/emdash/LICENSE)) |
| `noroshi-wp` ([wp/noroshi](wp/noroshi)) | GPL-2.0-or-later ([wp/noroshi/LICENSE](wp/noroshi/LICENSE)) |
