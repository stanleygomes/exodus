//! Environment that every terminal created through a [`Control`] gets.
//!
//! The server may have started before the desktop did, so its terminals
//! know nothing of the screen; the client does.

use serde_json::{Value, json};

use super::Control;
use super::session::SHELL_FLAVOR;

impl Control {
    /// Every terminal created from here on also gets `env`. What a layout
    /// already sets wins.
    #[must_use]
    pub fn with_terminal_env(mut self, env: Vec<(String, String)>) -> Self {
        self.terminal_env = env.into();
        self
    }

    /// `layout` with the environment of [`Control::with_terminal_env`] in
    /// each of its shells. The calls that create windows already do it.
    #[must_use]
    pub fn dress(&self, mut layout: Value) -> Value {
        if !self.terminal_env.is_empty() {
            put(&mut layout, &self.terminal_env);
        }
        layout
    }
}

fn put(node: &mut Value, env: &[(String, String)]) {
    for side in ["before", "after"] {
        if let Some(child) = node.get_mut("split").and_then(|s| s.get_mut(side)) {
            put(child, env);
        }
    }
    let Some(block) = node.get_mut("block").and_then(Value::as_object_mut) else {
        return;
    };
    if block.get("flavor").and_then(Value::as_str) != Some(SHELL_FLAVOR) {
        return;
    }
    let options = block.entry("options").or_insert_with(|| json!({}));
    let Some(options) = options.as_object_mut() else {
        return;
    };
    let vars = options.entry("env").or_insert_with(|| json!({}));
    if let Some(vars) = vars.as_object_mut() {
        for (name, value) in env {
            vars.entry(name.clone()).or_insert_with(|| json!(value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_layout;

    #[test]
    fn every_shell_of_the_layout_gets_it_and_the_layout_wins() {
        let env = [("A".to_owned(), "1".to_owned())];
        let own = shell_layout(Some(json!({ "cwd": "/x", "env": { "A": "mine" } })));
        let other = json!({ "block": { "flavor": "outro" } });
        let right = json!({ "split": { "before": own, "after": other } });
        let mut layout = json!({ "split": { "before": shell_layout(None), "after": right } });
        put(&mut layout, &env);
        let split = &layout["split"];
        assert_eq!(split["before"]["block"]["options"]["env"]["A"], "1");
        let right = &split["after"]["split"];
        assert_eq!(right["before"]["block"]["options"]["env"]["A"], "mine");
        assert_eq!(right["before"]["block"]["options"]["cwd"], "/x");
        assert_eq!(right["after"], other);
    }
}
