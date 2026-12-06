# noroshi

**Forward alert emails to the chat apps you actually look at.**

Security plugins, cron jobs, and hosting panels love to send alerts by email — and email is exactly where alerts go to be ignored. noroshi picks those messages up and relays them to Slack, Discord, or any webhook, within seconds. Microsoft Teams, Google Chat and Telegram are implemented too, but not yet tried against the real services. (*Noroshi* is Japanese for a signal fire: the beacon lit on a hilltop to warn the next one down the line.)

> **Status:** early. The IMAP watcher (`noroshi`) works and is released from v0.1; the WordPress plugin and the TypeScript packages are planned. See [docs/roadmap.md](docs/roadmap.md).

## The family

noroshi is one repository with one configuration model and several front ends, each fitting a different place an alert email can be caught.

| Component | Path | Language | Catches mail by | Status |
|---|---|---|---|---|
| `noroshi` | [crates/noroshi](crates/noroshi) | Rust | Watching any mailbox over IMAP IDLE | v0.1 |
| `noroshi-wp` | [wp/noroshi](wp/noroshi) | PHP | Hooking WordPress `wp_mail` | planned |
| `@noroshi/core` | [packages/core](packages/core) | TypeScript | — (library: call `notify()` yourself, e.g. from Astro) | planned |
| `noroshi-emdash` | [packages/emdash](packages/emdash) | TypeScript | Hooking EmDash `email:afterSend` | planned |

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
v=v0.1.0 t=x86_64-unknown-linux-musl   # or aarch64-unknown-linux-musl
curl -fsSLO https://github.com/otaqq/noroshi/releases/download/$v/noroshi-$v-$t.tar.gz
curl -fsSLO https://github.com/otaqq/noroshi/releases/download/$v/SHA256SUMS
sha256sum --ignore-missing -c SHA256SUMS && tar -xzf noroshi-$v-$t.tar.gz && cd noroshi-$v-$t
```

The container image is `ghcr.io/otaqq/noroshi` (linux/amd64 and linux/arm64). To build from source instead: `cargo build --release -p noroshi` (the binary lands in `target/release/noroshi`), or `docker build -f crates/noroshi/Dockerfile -t ghcr.io/otaqq/noroshi:0.1 .` from the repository root.

1. Write the configuration, starting from [crates/noroshi/deploy/config.example.toml](crates/noroshi/deploy/config.example.toml); every field is in [docs/config.md](docs/config.md). Keep secrets out of it: use `*_env` fields.
2. Put the secrets in an environment file, one `NAME=value` per line. Do not add a comment after a value: systemd reads it as part of the value.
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

After editing `config.toml`, `sudo systemctl reload noroshi` applies it without dropping the connections of unchanged mailboxes; an invalid file is logged and the running configuration kept. A changed secret in the environment file needs `sudo systemctl restart noroshi`.

### Docker Compose

```bash
cd crates/noroshi/deploy/compose
mkdir config
cp ../config.example.toml config/config.toml   # then edit
cp .env.example .env                          # then fill in
docker compose up -d
docker compose exec noroshi /usr/local/bin/noroshi check
docker compose logs -f
```

The image holds only the static binary (no shell) and runs as UID 65532; the state is kept in the `state` volume. A container health check comes with the web UI in v0.2. After editing `config/config.toml`, `docker compose kill -s HUP noroshi` reloads it (a changed `.env` needs `docker compose up -d`). The directory is mounted rather than the file because editors replace the file on save, and a single-file mount keeps showing the old one.

### Kubernetes (Helm)

The chart is published with the watcher from v0.2 on (until then, install it from `crates/noroshi/deploy/helm` in a clone). Write the configuration without `[state]` and `[web]`, which the chart sets, and put the secrets in a Secret:

```bash
kubectl create secret generic noroshi-secrets \
  --from-literal=NOROSHI_ALERTS_PASSWORD='…' --from-literal=NOROSHI_SLACK_URL='…'
helm install noroshi oci://ghcr.io/otaqq/charts/noroshi --version 0.2.0 \
  --set-file config=config.toml --set envFromSecret=noroshi-secrets
kubectl port-forward deploy/noroshi 7878   # the status page: http://localhost:7878/
```

It runs one Pod (`Recreate`), keeps the state on a small PVC, restarts the Pod when the configuration changes, and checks it with `noroshi healthcheck`. See `values.yaml` for the rest.

### Footprint

The release profile in `Cargo.toml` favours size (`opt-level = "s"`, LTO, one codegen unit, stripped). Measured with Rust 1.99 on x86_64 Linux with 8 CPUs, watching a Gmail inbox over IMAP IDLE, 20 seconds after start (`VmRSS` in `/proc/<pid>/status`):

| | static musl (container image) | glibc |
|---|---|---|
| Binary | 5.4 MB | 5.3 MB |
| Resident memory, 1 mailbox | 6.6 MB | 8.4 MB |
| Resident memory, 5 mailboxes | 6.9 MB | 8.8 MB |

The container image is 5.4 MB. The async runtime starts one worker thread per CPU, and handling a message briefly holds up to 1 MiB of it.

## Documentation

- [docs/design.md](docs/design.md) — goals, non-goals, architecture, and the decisions behind them
- [docs/config.md](docs/config.md) — the shared configuration spec (notifiers and rules)
- [docs/notifiers.md](docs/notifiers.md) — how each chat app is addressed
- [docs/development.md](docs/development.md) — toolchain, repository layout, release tags
- [docs/roadmap.md](docs/roadmap.md) — what is done and what is next

## License

Apache License 2.0, except where a component says otherwise. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

| Component | License |
|---|---|
| `noroshi` | Apache-2.0 |
| `@noroshi/core` ([packages/core](packages/core)) | MIT ([packages/core/LICENSE](packages/core/LICENSE)) |
| `noroshi-emdash` ([packages/emdash](packages/emdash)) | MIT ([packages/emdash/LICENSE](packages/emdash/LICENSE)) |
| `noroshi-wp` ([wp/noroshi](wp/noroshi)) | GPL-2.0-or-later ([wp/noroshi/LICENSE](wp/noroshi/LICENSE)) |
