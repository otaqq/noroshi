//! noroshi: watch IMAP mailboxes and forward matching mail to chat notifiers.
//!
//! Exit status: 0 success, 1 a notification or check failed, 2 the
//! configuration or the command line is invalid.

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Args, Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use noroshi::check::delete_problems;
use noroshi::config::Config;
use noroshi::dispatch::{Delivery, Dispatcher};
use noroshi::live::Live;
use noroshi::mail::ParsedMail;
use noroshi::reload::{CHECK_INTERVAL, ConfigFile};
use noroshi::resend::Resender;
use noroshi::state::FileStateStore;
use noroshi::status::Status;
use noroshi::watch::{TlsConnector, WatchOptions, probe};
use noroshi::watchers::Watchers;
use noroshi::web;
use noroshi_core::{RetryPolicy, SendError, Sender};

const DEFAULT_CONFIG: &str = "/etc/noroshi/config.toml";

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// Configuration file.
    #[arg(short, long, global = true, env = "NOROSHI_CONFIG", default_value = DEFAULT_CONFIG)]
    config: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Watch every configured mailbox and forward matching mail.
    Run,
    /// Validate the configuration and log in to every mailbox (read-only).
    Check {
        /// Only validate the file; do not connect to the mailboxes.
        #[arg(long)]
        no_connect: bool,
    },
    /// Send one notification: through the rules, or straight to --notifier.
    Send(SendArgs),
    /// Exit 0 if the running watcher answers on its [web] listener.
    Healthcheck,
}

#[derive(Args)]
struct SendArgs {
    /// Title (matched by the rules' `subject` conditions).
    #[arg(long)]
    title: String,
    /// Body text; `-` reads it from standard input.
    #[arg(long, default_value = "")]
    body: String,
    /// From address (matched by the rules' `from` conditions).
    #[arg(long, default_value = "")]
    from: String,
    /// To address (matched by the rules' `to` conditions); repeatable.
    #[arg(long)]
    to: Vec<String>,
    /// Send to this notifier without evaluating the rules; repeatable.
    #[arg(long)]
    notifier: Vec<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let default_level = match cli.command {
        Command::Run => "info",
        _ => "warn",
    };
    let filter =
        EnvFilter::try_from_env("NOROSHI_LOG").unwrap_or_else(|_| EnvFilter::new(default_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal())
        .init();

    // Before loading, so that `run` notices a change made while it starts
    let file = ConfigFile::new(&cli.config);
    let loaded = match cli.command {
        Command::Healthcheck => Config::web_only_from_path(&cli.config),
        _ => Config::from_path(&cli.config),
    };
    let config = match loaded {
        Ok(c) => c,
        Err(e) => {
            eprintln!("noroshi: {e}");
            return ExitCode::from(2);
        }
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("noroshi: cannot start the async runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(async {
        match cli.command {
            Command::Run => run(file, config).await,
            Command::Check { no_connect } => check(&cli.config, config, no_connect).await,
            Command::Send(args) => send(config, args).await,
            Command::Healthcheck => healthcheck(config).await,
        }
    })
}

/// `noroshi run`: one task per mailbox until SIGTERM / Ctrl-C; SIGHUP,
/// or a change of the file, reloads the configuration.
async fn run(mut file: ConfigFile, config: Config) -> ExitCode {
    if config.mailboxes.is_empty() {
        eprintln!("noroshi: no [[mailbox]] is configured; nothing to watch");
        return ExitCode::from(2);
    }
    let state = match FileStateStore::open(&config.state.dir) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!(
                "noroshi: state directory {}: {e}",
                config.state.dir.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let (connector, sender) = match (TlsConnector::new(), new_sender()) {
        (Ok(c), Ok(s)) => (Arc::new(c), s),
        (Err(e), _) => return fail(format!("cannot set up TLS: {e}")),
        (_, Err(e)) => return fail(e.to_string()),
    };
    let mut signals = match Signals::new() {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot install the signal handlers: {e}")),
    };
    let listener = match &config.web {
        Some(w) => match tokio::net::TcpListener::bind(w.listen).await {
            Ok(l) => Some(l),
            Err(e) => return fail(format!("web: cannot listen on {}: {e}", w.listen)),
        },
        None => None,
    };
    let history = config.web.as_ref().map_or(0, |w| w.history);
    let status = Arc::new(Status::new(&[], history));
    let live = Arc::new(Live::new(
        Dispatcher::new(&config, sender).with_history(status.history().clone()),
        config.mailboxes.clone(),
    ));
    let opts = Arc::new(WatchOptions::default());
    let app = Arc::new(web::App {
        status: status.clone(),
        resender: Resender::new(
            live.clone(),
            connector.clone(),
            status.history().clone(),
            opts.command_timeout,
        ),
    });
    let mut watchers = Watchers::new(connector, state, live.clone(), status.clone(), opts);
    watchers.apply(&config.mailboxes);
    tracing::info!(
        mailboxes = watchers.len(),
        "noroshi {} started",
        env!("CARGO_PKG_VERSION")
    );
    let web_server = async move {
        match listener {
            Some(l) => {
                if let Ok(addr) = l.local_addr() {
                    tracing::info!(%addr, "web listener started");
                }
                web::serve(l, app).await
            }
            None => std::future::pending().await,
        }
    };
    tokio::pin!(web_server);

    let mut running = config;
    let mut checks = tokio::time::interval(CHECK_INTERVAL);
    checks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            signal = signals.next() => match signal {
                Signal::Stop => {
                    tracing::info!("shutting down");
                    return ExitCode::SUCCESS;
                }
                Signal::Reload => {
                    file.loading();
                    reload(file.path(), &mut running, &live, &mut watchers, &status);
                }
            },
            _ = checks.tick() => if file.check() {
                file.loading();
                reload(file.path(), &mut running, &live, &mut watchers, &status);
            },
            // `watch` never returns, so this is a panic.
            ended = watchers.ended() => {
                tracing::error!(error = ?ended, "a mailbox watcher stopped unexpectedly");
                return ExitCode::FAILURE;
            }
            ended = &mut web_server => {
                tracing::error!(error = ?ended.err(), "the web listener stopped unexpectedly");
                return ExitCode::FAILURE;
            }
        }
    }
}

/// Re-reads the configuration and applies it: rules and notifiers at once,
/// mailboxes by starting, stopping or reconnecting only those that changed.
/// An invalid file is logged, shown on the status page, and the running
/// configuration kept. `[web]` and
/// `[state]` keep their values until a restart.
fn reload<S: noroshi::watch::StateStore + 'static>(
    path: &Path,
    running: &mut Config,
    live: &Live,
    watchers: &mut Watchers<TlsConnector, S>,
    status: &Status,
) {
    tracing::info!(path = %path.display(), "reloading the configuration");
    let loaded = Config::from_path(path)
        .map_err(|e| e.public())
        .and_then(|new| match new.mailboxes.is_empty() {
            true => Err("no [[mailbox]] is configured".to_string()),
            false => Ok(new),
        })
        .and_then(|new| Ok((new, new_sender().map_err(|e| e.to_string())?)));
    let (new, sender) = match loaded {
        Ok(l) => l,
        Err(error) => {
            tracing::error!(%error, "not reloaded; the running configuration is kept");
            status.config_refused(error);
            return;
        }
    };
    if new.web != running.web {
        tracing::warn!("[web] changes take effect after a restart");
    }
    if new.state != running.state {
        tracing::warn!("[state] changes take effect after a restart");
    }
    live.replace(
        Dispatcher::new(&new, sender).with_history(status.history().clone()),
        new.mailboxes.clone(),
    );
    let changes = watchers.apply(&new.mailboxes);
    status.config_loaded();
    tracing::info!(
        notifiers = new.notifiers.len(),
        rules = new.rules.len(),
        started = ?changes.started,
        stopped = ?changes.stopped,
        reconnected = ?changes.restarted,
        "configuration reloaded"
    );
    *running = Config {
        web: running.web.clone(),
        state: running.state.clone(),
        ..new
    };
}

/// What a signal asks of `run`.
enum Signal {
    Stop,
    Reload,
}

/// SIGTERM (systemd, Docker, Kubernetes) and Ctrl-C stop; SIGHUP reloads.
struct Signals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    hup: tokio::signal::unix::Signal,
}

impl Signals {
    fn new() -> std::io::Result<Signals> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Signals {
                term: signal(SignalKind::terminate())?,
                hup: signal(SignalKind::hangup())?,
            })
        }
        #[cfg(not(unix))]
        Ok(Signals {})
    }

    async fn next(&mut self) -> Signal {
        #[cfg(unix)]
        {
            tokio::select! {
                _ = self.term.recv() => Signal::Stop,
                _ = tokio::signal::ctrl_c() => Signal::Stop,
                _ = self.hup.recv() => Signal::Reload,
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
            Signal::Stop
        }
    }
}

/// `noroshi check`: prints one line per finding; exit 1 if any is a problem.
async fn check(path: &std::path::Path, config: Config, no_connect: bool) -> ExitCode {
    let mut ok = true;
    println!(
        "ok    config {}: {} mailbox(es), {} notifier(s), {} rule(s)",
        path.display(),
        config.mailboxes.len(),
        config.notifiers.len(),
        config.rules.len()
    );
    if no_connect {
        return ExitCode::SUCCESS;
    }

    match FileStateStore::open(&config.state.dir) {
        Ok(_) => println!("ok    state directory {}", config.state.dir.display()),
        Err(e) => {
            ok = false;
            println!("FAIL  state directory {}: {e}", config.state.dir.display());
        }
    }

    let connector = match TlsConnector::new() {
        Ok(c) => c,
        Err(e) => return fail(format!("cannot set up TLS: {e}")),
    };
    let timeout = WatchOptions::default().command_timeout;
    for m in &config.mailboxes {
        let label = format!(
            "mailbox \"{}\" ({}@{}, {})",
            m.name, m.username, m.host, m.folder
        );
        match probe(m, &connector, timeout).await {
            Ok(info) => {
                let wait = if info.idle {
                    "IDLE".to_string()
                } else {
                    format!("no IDLE, polled every {} s", m.poll_interval.as_secs())
                };
                println!("ok    {label}: {} message(s), {wait}", info.exists);
                for problem in delete_problems(&config, m, &info.delete) {
                    ok = false;
                    println!("FAIL  {label}: {problem}");
                }
            }
            Err(e) => {
                ok = false;
                println!("FAIL  {label}: {e}");
            }
        }
    }
    if !config.notifiers.is_empty() {
        println!(
            "note  notifiers are not contacted; try one with: noroshi send --notifier NAME --title test"
        );
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `noroshi send`: one notification, reported per notifier on standard error.
async fn send(config: Config, args: SendArgs) -> ExitCode {
    if let Some(unknown) = args
        .notifier
        .iter()
        .find(|n| !config.notifiers.iter().any(|c| &c.name == *n))
    {
        eprintln!("noroshi: unknown notifier \"{unknown}\"");
        return ExitCode::from(2);
    }
    let body = if args.body == "-" {
        let mut text = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut text) {
            return fail(format!("cannot read the body from standard input: {e}"));
        }
        text.trim_end().to_string()
    } else {
        args.body
    };
    let sender = match new_sender() {
        Ok(s) => s,
        Err(e) => return fail(e.to_string()),
    };
    let dispatcher = Dispatcher::new(&config, sender);
    let mail = ParsedMail {
        from: args.from,
        to: args.to,
        subject: args.title,
        date: None,
        body,
    };

    let deliveries = if args.notifier.is_empty() {
        let outcome = dispatcher.dispatch(&mail, None).await;
        if outcome.decision.rules.is_empty() {
            eprintln!("no rule matched; nothing sent");
        } else if outcome.deliveries.is_empty() {
            eprintln!(
                "rule \"{}\" notifies nobody; nothing sent",
                outcome.decision.rules[0]
            );
        }
        outcome.deliveries
    } else {
        dispatcher.send_to(&mail, &args.notifier).await
    };
    report(&deliveries)
}

/// `noroshi healthcheck`: for container health checks (the image has no
/// shell or curl). Exit 2 without a `[web]` section. `config` holds only
/// `[state]` and `[web]` ([`Config::web_only_from_path`]).
async fn healthcheck(config: Config) -> ExitCode {
    let Some(w) = config.web else {
        eprintln!("noroshi: healthcheck needs a [web] section in the configuration");
        return ExitCode::from(2);
    };
    match web::healthcheck(w.listen, web::HEALTHCHECK_TIMEOUT).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => fail(e.to_string()),
    }
}

/// Prints one line per delivery; failure if any failed.
fn report(deliveries: &[Delivery]) -> ExitCode {
    let mut ok = true;
    for d in deliveries {
        let via = if d.rule.is_empty() {
            String::new()
        } else {
            format!(" (rule \"{}\")", d.rule)
        };
        match &d.result {
            Ok(()) => eprintln!("sent    {}{via}", d.notifier),
            Err(e) => {
                ok = false;
                eprintln!("FAILED  {}{via}: {e}", d.notifier);
            }
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn fail(message: String) -> ExitCode {
    eprintln!("noroshi: {message}");
    ExitCode::FAILURE
}

/// The sender of every command, with this program's name and version as the `User-Agent`.
fn new_sender() -> Result<Sender, SendError> {
    Sender::with_user_agent(
        RetryPolicy::default(),
        concat!("noroshi/", env!("CARGO_PKG_VERSION")),
    )
}
