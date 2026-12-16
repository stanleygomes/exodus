//! `EXODUS_TOUR=shots` (só para QA visual): segue um roteiro de
//! `EXODUS_TOUR_SCRIPT` (um passo por linha) e, a cada `shot`, chama o
//! comando de `EXODUS_SHOT_CMD` com o nome do print e espera ele acabar.
//! Assim dá para fotografar todas as telas num display virtual, sem
//! gerenciador de janelas e sem tocar na tela de ninguém.
//!
//! Passos (`#` comenta):
//! - `wait MS`: pausa.
//! - `key ctrl-shift-k`: uma tecla (sintaxe do GPUI).
//! - `type texto`: digita o texto, letra por letra.
//! - `click X Y` / `dclick X Y` / `rclick X Y` / `move X Y`: mouse.
//! - `down X Y` / `hold X Y` / `up X Y`: arrastar (apertar, mover com o
//!   botão apertado, soltar).
//! - `tab N`: vai para a N-ésima aba da lateral (0 = a primeira).
//! - `open CAMINHO`: abre o arquivo num editor.
//! - `settings`: abre as Configurações; `win settings|main` escolhe a
//!   janela que recebe teclas e cliques.
//! - `shot NOME`: espera o quadro assentar e chama o comando.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, AppContext, AsyncWindowContext, Context, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput, Window, point, px,
};

use super::Root;

/// Pausa padrão entre passos (o render por software é lento).
const SETTLE: Duration = Duration::from_millis(400);
/// Espera antes do primeiro passo (abas e detecção chegarem).
const BOOT: Duration = Duration::from_secs(4);

/// Um passo do roteiro.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Wait(u64),
    Key(String),
    Type(String),
    Mouse(MouseKind, f32, f32),
    Tab(usize),
    Open(PathBuf),
    Settings,
    Target(bool),
    Shot(String),
}

/// Tipo de gesto do mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseKind {
    Move,
    Click,
    Double,
    Right,
    Down,
    Hold,
    Up,
}

/// Lê o roteiro; linha que não entende vai para o log e é pulada.
fn parse(text: &str) -> Vec<Step> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|line| {
            let step = parse_line(line);
            if step.is_none() {
                tracing::warn!(line, "passo do roteiro não entendido");
            }
            step
        })
        .collect()
}

fn parse_line(line: &str) -> Option<Step> {
    let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
    let xy = || {
        let mut it = rest.split_whitespace().map(str::parse::<f32>);
        Some((it.next()?.ok()?, it.next()?.ok()?))
    };
    let mouse = |kind| xy().map(|(x, y)| Step::Mouse(kind, x, y));
    match cmd {
        "wait" => rest.parse().ok().map(Step::Wait),
        "key" => Some(Step::Key(rest.to_owned())),
        "type" => Some(Step::Type(rest.to_owned())),
        "move" => mouse(MouseKind::Move),
        "click" => mouse(MouseKind::Click),
        "dclick" => mouse(MouseKind::Double),
        "rclick" => mouse(MouseKind::Right),
        "down" => mouse(MouseKind::Down),
        "hold" => mouse(MouseKind::Hold),
        "up" => mouse(MouseKind::Up),
        "tab" => rest.parse().ok().map(Step::Tab),
        "open" => Some(Step::Open(PathBuf::from(rest))),
        "settings" => Some(Step::Settings),
        "win" => Some(Step::Target(rest == "settings")),
        "shot" => Some(Step::Shot(rest.to_owned())),
        _ => None,
    }
}

/// A tecla de um caractere digitado.
fn char_key(c: char) -> Keystroke {
    let key = match c {
        ' ' => "space".to_owned(),
        _ => c.to_lowercase().collect(),
    };
    Keystroke {
        modifiers: Modifiers {
            shift: c.is_uppercase(),
            ..Modifiers::default()
        },
        key,
        key_char: Some(c.to_string()),
    }
}

/// Os eventos de um gesto do mouse em `(x, y)`.
fn mouse_events(kind: MouseKind, x: f32, y: f32) -> Vec<PlatformInput> {
    let position = point(px(x), px(y));
    let moved = PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: None,
        modifiers: Modifiers::default(),
    });
    let left = MouseButton::Left;
    let (button, clicks) = match kind {
        MouseKind::Move => return vec![moved],
        MouseKind::Hold => {
            return vec![PlatformInput::MouseMove(MouseMoveEvent {
                position,
                pressed_button: Some(left),
                modifiers: Modifiers::default(),
            })];
        }
        MouseKind::Down => {
            return vec![PlatformInput::MouseDown(MouseDownEvent {
                button: left,
                position,
                modifiers: Modifiers::default(),
                click_count: 1,
                first_mouse: false,
            })];
        }
        MouseKind::Up => {
            return vec![PlatformInput::MouseUp(MouseUpEvent {
                button: left,
                position,
                modifiers: Modifiers::default(),
                click_count: 1,
            })];
        }
        MouseKind::Click => (MouseButton::Left, 1),
        MouseKind::Double => (MouseButton::Left, 2),
        MouseKind::Right => (MouseButton::Right, 1),
    };
    let mut out = vec![moved];
    for click_count in 1..=clicks {
        out.push(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        }));
        out.push(PlatformInput::MouseUp(MouseUpEvent {
            button,
            position,
            modifiers: Modifiers::default(),
            click_count,
        }));
    }
    out
}

/// Os eventos de entrada de um passo (vazio = não é de entrada).
fn input_events(step: &Step) -> Vec<PlatformInput> {
    match step {
        Step::Mouse(kind, x, y) => mouse_events(*kind, *x, *y),
        _ => Vec::new(),
    }
}

/// Chama o comando do print (`EXODUS_SHOT_CMD NOME`) e espera ele
/// acabar; sem comando, só o marcador no log (já posto pelo passeio).
async fn shoot(cx: &AsyncWindowContext, name: String) {
    let Ok(cmd) = std::env::var("EXODUS_SHOT_CMD") else {
        return;
    };
    let run = cx
        .background_executor()
        .spawn(async move {
            std::process::Command::new(cmd)
                .args(name.split_whitespace())
                .status()
        })
        .await;
    if let Err(e) = run {
        tracing::warn!(error = %e, "comando do print falhou");
    }
}

impl Root {
    /// Começa o passeio de prints, se o roteiro existir.
    pub(super) fn shots_tour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let script = std::env::var("EXODUS_TOUR_SCRIPT").unwrap_or_default();
        let steps = match std::fs::read_to_string(&script) {
            Ok(text) => parse(&text),
            Err(e) => return tracing::warn!(error = %e, script, "roteiro não abriu"),
        };
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(BOOT).await;
            let main = cx.window_handle();
            let mut target = main;
            for step in steps {
                tracing::info!(?step, "passeio de prints");
                match step {
                    Step::Wait(ms) => {
                        cx.background_executor()
                            .timer(Duration::from_millis(ms))
                            .await;
                        continue;
                    }
                    Step::Shot(name) => {
                        cx.background_executor().timer(SETTLE).await;
                        shoot(cx, name).await;
                        continue;
                    }
                    // As Configurações abrem por cima da janela principal:
                    // a captura é sempre dela.
                    Step::Target(_) => {
                        target = main;
                        continue;
                    }
                    _ => {}
                }
                run_step(&this, target, &step, cx);
                cx.background_executor().timer(SETTLE).await;
            }
        })
        .detach();
    }
}

/// Faz um passo que mexe na janela (tecla, mouse, aba, arquivo).
fn run_step(
    this: &gpui::WeakEntity<Root>,
    target: AnyWindowHandle,
    step: &Step,
    cx: &mut AsyncWindowContext,
) {
    let keys: Vec<Keystroke> = match step {
        Step::Key(k) => Keystroke::parse_with_os(k, gpui::OperatingSystem::Linux)
            .ok()
            .into_iter()
            .collect(),
        Step::Type(text) => text.chars().map(char_key).collect(),
        _ => Vec::new(),
    };
    let events = input_events(step);
    let _ = cx.update_window(target, |_, window, cx| {
        for key in keys {
            window.dispatch_keystroke(key, cx);
        }
        for event in events {
            window.dispatch_event(event, cx);
        }
    });
    let _ = this.update_in(cx, |r, window, cx| match step {
        Step::Tab(i) => {
            if let Some(key) = r.all_display_tabs().get(*i).cloned() {
                r.activate(&key, window, cx);
            }
        }
        Step::Open(path) => r.open_editor(path.clone(), None, None, window, cx),
        Step::Settings => r.open_settings(window, cx),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roteiro_vira_passos_e_pula_o_que_nao_entende() {
        let steps = parse("# c\nwait 10\nkey ctrl-k\nclick 1 2.5\nxx\nshot 01-a\nwin settings");
        assert_eq!(
            steps,
            vec![
                Step::Wait(10),
                Step::Key("ctrl-k".into()),
                Step::Mouse(MouseKind::Click, 1.0, 2.5),
                Step::Shot("01-a".into()),
                Step::Target(true),
            ]
        );
    }

    #[test]
    fn letra_maiuscula_vai_com_shift() {
        let k = char_key('A');
        assert!(k.modifiers.shift);
        assert_eq!(k.key, "a");
        assert_eq!(char_key(' ').key, "space");
    }
}
