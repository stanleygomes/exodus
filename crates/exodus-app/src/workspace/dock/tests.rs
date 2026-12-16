use exodus_proto::BlockId;

use super::{Anchor, App, Dock, Node, Side};
use crate::workspace::layout::{PaneLayout, PaneSplit};

fn b(id: &str) -> BlockId {
    id.into()
}

/// Dois terminais lado a lado (`a` | `b`).
fn two() -> PaneLayout {
    PaneLayout::Split(Box::new(PaneSplit {
        id: Some("split:1".into()),
        vertical: false,
        ratio: 5000,
        before: PaneLayout::Leaf(b("a")),
        after: PaneLayout::Leaf(b("b")),
    }))
}

fn leaves(dock: &Dock) -> Vec<Node> {
    let base = Node::from_layout(Some(&two()), None);
    dock.tree(base).map(|t| t.leaves()).unwrap_or_default()
}

#[test]
fn app_ao_lado_de_um_terminal_entra_entre_os_dois() {
    let mut dock = Dock::default();
    dock.place(App::Git, Anchor::Block(b("a")), Side::Right);
    assert_eq!(
        leaves(&dock),
        vec![
            Node::Block(b("a")),
            Node::App(App::Git),
            Node::Block(b("b"))
        ]
    );
}

#[test]
fn app_na_area_inteira_fica_na_borda() {
    let mut dock = Dock::default();
    dock.place(App::Notes, Anchor::Root, Side::Left);
    dock.place(App::Files, Anchor::App(App::Notes), Side::Bottom);
    assert_eq!(
        leaves(&dock),
        vec![
            Node::App(App::Notes),
            Node::App(App::Files),
            Node::Block(b("a")),
            Node::Block(b("b")),
        ]
    );
}

#[test]
fn terminal_que_sumiu_vale_como_a_area() {
    let mut dock = Dock::default();
    dock.place(App::Git, Anchor::Block(b("x")), Side::Right);
    let last = leaves(&dock).pop();
    assert_eq!(last, Some(Node::App(App::Git)));
}

#[test]
fn fechar_passa_os_vizinhos_para_a_ancora() {
    let mut dock = Dock::default();
    dock.place(App::Git, Anchor::Block(b("b")), Side::Right);
    dock.place(App::Files, Anchor::App(App::Git), Side::Bottom);
    dock.close(App::Git);
    assert_eq!(dock.apps(), vec![App::Files]);
    assert_eq!(
        dock.placement(App::Files).map(|p| p.anchor.clone()),
        Some(Anchor::Block(b("b")))
    );
}

#[test]
fn mover_e_trocar() {
    let mut dock = Dock::default();
    dock.place(App::Git, Anchor::Root, Side::Right);
    dock.place(App::Files, Anchor::Block(b("a")), Side::Left);
    dock.swap(App::Git, App::Files);
    assert_eq!(leaves(&dock)[0], Node::App(App::Git));
    // Mover para o lado de si mesmo não faz nada.
    dock.place(App::Git, Anchor::App(App::Git), Side::Top);
    assert_eq!(leaves(&dock)[0], Node::App(App::Git));
    dock.place(App::Git, Anchor::Block(b("b")), Side::Top);
    assert_eq!(
        leaves(&dock),
        vec![
            Node::Block(b("a")),
            Node::App(App::Git),
            Node::Block(b("b")),
            Node::App(App::Files),
        ]
    );
}

#[test]
fn sem_terminais_o_app_e_a_arvore() {
    let mut dock = Dock::default();
    dock.place(App::Notes, Anchor::Root, Side::Right);
    assert_eq!(dock.tree(None), Some(Node::App(App::Notes)));
}

#[test]
fn ida_e_volta_pelo_arquivo() {
    let mut dock = Dock::default();
    dock.place(App::Git, Anchor::Block(b("block:1")), Side::Top);
    dock.place(App::Notes, Anchor::App(App::Git), Side::Right);
    dock.set_size(App::Git, 0.99);
    let back = Dock::from_json(&dock.to_json());
    assert_eq!(back.items, dock.items);
    assert!((back.items[0].size - 0.9).abs() < f32::EPSILON);
}
