//! Binário `exodus`.

use std::io::Write as _;

use exodus_app::cli::Args;
use exodus_app::connection::Pick;
use exodus_app::terminal_view::font::{DEFAULT_SIZE, TermFont};
use gpui::App;
use tracing_subscriber::filter::LevelFilter;

fn init_log() {
    let level = match std::env::var("EXODUS_LOG").as_deref() {
        Ok("trace") => LevelFilter::TRACE,
        Ok("debug") => LevelFilter::DEBUG,
        Ok("info") => LevelFilter::INFO,
        Ok("error") => LevelFilter::ERROR,
        _ if std::env::var("EXODUS_TRACE_FRAMES").is_ok_and(|v| v == "1") => LevelFilter::INFO,
        _ => LevelFilter::WARN,
    };
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .init();
}

fn main() -> anyhow::Result<()> {
    init_log();
    // A CLI fala no idioma do sistema; o `[appearance] language` vale a
    // partir da janela (LiveConfig).
    exodus_app::i18n::set_locale(exodus_app::i18n::Locale::detect());
    let args = Args::parse(std::env::args().skip(1))?;
    if args.help {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{}", exodus_app::cli::help())?;
        return Ok(());
    }
    if args.version {
        // "exodus 1.2.3": o instalador do genesis compara com a release.
        let mut out = std::io::stdout().lock();
        writeln!(out, "exodus {}", env!("CARGO_PKG_VERSION"))?; // no-i18n: saída de máquina
        return Ok(());
    }
    if let Some((old, new)) = args.diff.clone() {
        // Com o Exodus aberto, o diff vai para ele; senão abre com o diff.
        let req = exodus_app::ipc::Request::Diff { old, new };
        if exodus_app::ipc::send(&req).is_ok() {
            return Ok(());
        }
        exodus_app::ipc::queue(req);
    }
    exodus_app::cli::check_display(|k| std::env::var(k).ok())?;
    let endpoint = args.endpoint()?;
    // Sem Rex rodando na máquina, sobe um (modo invisível).
    let local = exodus_app::connection::ensure_local(&endpoint);
    tracing::debug!(?local, "rex local");
    let pick = Pick {
        session: args.session.clone(),
        shell_options: None,
    };
    let font = TermFont::detect(exodus_app::bench::font_size().unwrap_or(DEFAULT_SIZE));
    gpui_platform::application().run(move |cx: &mut App| {
        exodus_app::app::open_window(endpoint, pick, font, cx);
        cx.activate(true);
    });
    Ok(())
}
