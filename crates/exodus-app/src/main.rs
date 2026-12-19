//! Binário `exodus`: abre a janela ou roda um subcomando da API
//! (`exodus help`).

use std::process::ExitCode;

use exodus_app::cli::Flow;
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

fn main() -> anyhow::Result<ExitCode> {
    init_log();
    // A CLI fala no idioma do sistema; o `[appearance] language` vale a
    // partir da janela (LiveConfig).
    exodus_app::i18n::set_locale(exodus_app::i18n::Locale::detect());
    let cli = match exodus_app::cli::parse(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(msg) => {
            use std::io::Write as _;
            let _ = writeln!(std::io::stderr().lock(), "exodus: {msg}"); // no-i18n: prefixo
            return Ok(ExitCode::from(2));
        }
    };
    let (endpoint, session) = match exodus_app::cli::run(cli) {
        Flow::Exit(code) => return Ok(ExitCode::from(code)),
        Flow::Window { endpoint, session } => (endpoint, session),
    };
    exodus_app::cli::check_display(|k| std::env::var(k).ok())?;
    let endpoint = exodus_app::cli::endpoint(endpoint.as_deref())?;
    // Sem Rex rodando na máquina, sobe um (modo invisível).
    let local = exodus_app::connection::ensure_local(&endpoint);
    tracing::debug!(?local, "rex local");
    let pick = Pick {
        session,
        shell_options: None,
    };
    let font = TermFont::detect(exodus_app::bench::font_size().unwrap_or(DEFAULT_SIZE));
    gpui_platform::application().run(move |cx: &mut App| {
        exodus_app::app::open_window(endpoint, pick, font, cx);
        cx.activate(true);
    });
    Ok(ExitCode::SUCCESS)
}
