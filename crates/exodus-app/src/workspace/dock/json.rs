//! As docas no arquivo de estado (`docks.json`): um objeto por aba com
//! os apps, a âncora, o lado e a fatia. O que não se entende fica de fora.

use serde_json::{Map, Value, json};

use super::{Anchor, App, Dock, Placement, Side};
use crate::workspace::layout::MIN_RATIO;

impl Dock {
    /// Para o arquivo de estado.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|p| {
                let anchor = match &p.anchor {
                    Anchor::Root => "root".to_owned(),
                    Anchor::Block(b) => format!("block={b}"),
                    Anchor::App(a) => format!("app={}", a.key()),
                };
                json!({ "app": p.app.key(), "anchor": anchor, "side": p.side.key(), "size": p.size })
            })
            .collect();
        json!({ "items": items })
    }

    /// Do arquivo de estado (o que não entender fica de fora).
    #[must_use]
    pub fn from_json(v: &Value) -> Self {
        let items = v.get("items").and_then(Value::as_array);
        let mut dock = Self::default();
        for item in items.into_iter().flatten() {
            if let Some(p) = placement_from(item).filter(|p| !dock.has(p.app)) {
                dock.items.push(p);
            }
        }
        dock
    }
}

fn placement_from(v: &Value) -> Option<Placement> {
    let app = App::parse(v.get("app")?.as_str()?)?;
    let anchor = match v.get("anchor")?.as_str()? {
        "root" => Anchor::Root,
        a => match a.split_once('=')? {
            ("block", b) => Anchor::Block(b.into()),
            ("app", x) => Anchor::App(App::parse(x)?),
            _ => return None,
        },
    };
    let side = Side::parse(v.get("side")?.as_str()?)?;
    #[allow(clippy::cast_possible_truncation)]
    let size = v.get("size")?.as_f64()? as f32;
    Some(Placement {
        app,
        anchor,
        side,
        size: size.clamp(MIN_RATIO, 1.0 - MIN_RATIO),
    })
}

/// As docas de todas as abas, para o arquivo de estado.
#[must_use]
pub fn docks_to_json<'a>(docks: impl Iterator<Item = (String, &'a Dock)>) -> Value {
    let map: Map<String, Value> = docks
        .filter(|(_, d)| !d.is_empty())
        .map(|(k, d)| (k, d.to_json()))
        .collect();
    Value::Object(map)
}
