use exodus_proto::{BlockId, LayoutNode};
use serde_json::json;

use super::{Dir, PaneLayout};

fn b(n: &str) -> BlockId {
    BlockId(format!("block:{n}"))
}

/// A | (B / C), como o Rex manda.
fn tree() -> PaneLayout {
    let node: LayoutNode = serde_json::from_value(json!({
        "rect": [0, 0, 1, 1],
        "split": {"split_id": "split:root", "direction": "horizontal", "ratio": 0.5,
          "before": {"rect": [0, 0, 0.5, 1], "block_id": "block:a"},
          "after": {"rect": [0.5, 0, 0.5, 1], "split": {"split_id": "split:right",
            "direction": "vertical", "ratio": 0.5,
            "before": {"rect": [0.5, 0, 0.5, 0.5], "block_id": "block:b"},
            "after": {"rect": [0.5, 0.5, 0.5, 0.5], "block_id": "block:c"}}}}
    }))
    .unwrap();
    PaneLayout::from_node(&node).unwrap()
}

#[test]
fn le_a_arvore_do_rex_na_ordem_da_tela() {
    let t = tree();
    assert_eq!(t.blocks(), vec![&b("a"), &b("b"), &b("c")]);
    assert_eq!(t.first_block(), Some(&b("a")));
    assert_eq!(t.last_block(), Some(&b("c")));
    let rects = t.rects();
    assert!((rects[2].1.y - 0.5).abs() < 1e-6 && (rects[2].1.x - 0.5).abs() < 1e-6);
}

#[test]
fn foco_por_direcao_acha_o_vizinho() {
    let t = tree();
    assert_eq!(t.neighbor(&b("a"), Dir::Right), Some(&b("b")));
    assert_eq!(t.neighbor(&b("c"), Dir::Left), Some(&b("a")));
    assert_eq!(t.neighbor(&b("b"), Dir::Down), Some(&b("c")));
    assert_eq!(t.neighbor(&b("c"), Dir::Up), Some(&b("b")));
    assert_eq!(t.neighbor(&b("a"), Dir::Left), None);
    assert_eq!(t.neighbor(&b("b"), Dir::Right), None);
}

#[test]
fn redimensionar_move_a_divisoria_mais_proxima() {
    let t = tree();
    // C para a esquerda: a divisória lado a lado é a da raiz.
    let border = t.border_for(&b("c"), Dir::Left).unwrap();
    assert_eq!((border.before, border.after), (b("a"), b("b")));
    assert!(!border.vertical && (border.ratio - 0.45).abs() < 1e-4);
    // B para baixo: a divisão vertical da direita cresce o de cima.
    let border = t.border_for(&b("b"), Dir::Down).unwrap();
    assert_eq!((border.before, border.after), (b("b"), b("c")));
    assert!(border.vertical && (border.ratio - 0.55).abs() < 1e-4);
    // A não tem divisão vertical acima dele.
    assert!(t.border_for(&b("a"), Dir::Up).is_none());
}

#[test]
fn arrastar_muda_a_proporcao_na_hora() {
    let mut t = tree();
    t.split_mut("split:right").unwrap().ratio = super::to_scaled(0.95);
    let right = t.split_mut("split:right").unwrap();
    assert!((right.fraction() - 0.9).abs() < 1e-4, "limitada a 90%");
    assert!(t.split_mut("split:nada").is_none());
}
