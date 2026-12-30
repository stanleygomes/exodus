//! Reading and writing of each `[section]` of the config.

use super::fields::{Reader, Writer};
use super::model::{Appearance, Editor, Moses, Notifications, Panel, Power, Tabs, Terminal};

/// A `[section]` of the config file.
pub(super) trait FileSection: Sized + Default {
    /// Table name in the TOML file.
    const NAME: &'static str;

    /// Read the section; a missing field is its default.
    fn read(r: &mut Reader<'_>) -> Self;

    /// Write only the fields that differ from `Self::default()`.
    fn write(&self, w: &mut Writer<'_>);
}

impl FileSection for Appearance {
    const NAME: &'static str = "appearance";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            mode: r.choice("mode", d.mode),
            light_theme: r.string("light_theme", &d.light_theme),
            dark_theme: r.string("dark_theme", &d.dark_theme),
            language: r.string("language", &d.language),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.choice("mode", self.mode, d.mode);
        w.string("light_theme", &self.light_theme, &d.light_theme);
        w.string("dark_theme", &self.dark_theme, &d.dark_theme);
        w.string("language", &self.language, &d.language);
    }
}

impl FileSection for Terminal {
    const NAME: &'static str = "terminal";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            font_family: r.string("font_family", &d.font_family),
            font_size: r.float("font_size", d.font_size, 6.0..=72.0),
            cursor_style: r.choice("cursor_style", d.cursor_style),
            cursor_blink: r.boolean("cursor_blink", d.cursor_blink),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.string("font_family", &self.font_family, &d.font_family);
        w.float("font_size", self.font_size, d.font_size);
        w.choice("cursor_style", self.cursor_style, d.cursor_style);
        w.boolean("cursor_blink", self.cursor_blink, d.cursor_blink);
    }
}

impl FileSection for Tabs {
    const NAME: &'static str = "tabs";

    fn read(r: &mut Reader<'_>) -> Self {
        Self {
            close_last: r.choice("close_last", Self::default().close_last),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        w.choice("close_last", self.close_last, Self::default().close_last);
    }
}

impl FileSection for Power {
    const NAME: &'static str = "power";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            inhibit_suspend: r.choice("inhibit_suspend", d.inhibit_suspend),
            inhibit_lid: r.boolean("inhibit_lid", d.inhibit_lid),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.choice("inhibit_suspend", self.inhibit_suspend, d.inhibit_suspend);
        w.boolean("inhibit_lid", self.inhibit_lid, d.inhibit_lid);
    }
}

impl FileSection for Editor {
    const NAME: &'static str = "editor";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            trim_trailing_whitespace: r
                .boolean("trim_trailing_whitespace", d.trim_trailing_whitespace),
            insert_final_newline: r.boolean("insert_final_newline", d.insert_final_newline),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.boolean(
            "trim_trailing_whitespace",
            self.trim_trailing_whitespace,
            d.trim_trailing_whitespace,
        );
        w.boolean(
            "insert_final_newline",
            self.insert_final_newline,
            d.insert_final_newline,
        );
    }
}

impl FileSection for Notifications {
    const NAME: &'static str = "notifications";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        // `ports` (aviso de porta aberta) existiu só na v1.6.0: lida e
        // ignorada, para não virar aviso de chave desconhecida.
        let _ = r.boolean("ports", true);
        Self {
            enabled: r.boolean("enabled", d.enabled),
            sound: r.boolean("sound", d.sound),
            only_unfocused: r.boolean("only_unfocused", d.only_unfocused),
            updates: r.boolean("updates", d.updates),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.boolean("enabled", self.enabled, d.enabled);
        w.boolean("sound", self.sound, d.sound);
        w.boolean("only_unfocused", self.only_unfocused, d.only_unfocused);
        w.boolean("updates", self.updates, d.updates);
    }
}

impl FileSection for Panel {
    const NAME: &'static str = "panel";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        // `width` era a largura do painel direito, que virou painéis: a
        // chave antiga é aceita calada e sai no próximo save.
        let _ = r.item("width");
        Self {
            tab: r.choice("tab", d.tab),
            card: r.choice("card", d.card),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.table().remove("width");
        w.choice("tab", self.tab, d.tab);
        w.choice("card", self.card, d.card);
    }
}

impl FileSection for Moses {
    const NAME: &'static str = "moses";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            command: r.string("command", &d.command),
            skip_permissions: r.boolean("skip_permissions", d.skip_permissions),
            name: r.string("name", &d.name),
            avatar: r.string("avatar", &d.avatar),
            host: r.string("host", &d.host),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.string("command", &self.command, &d.command);
        w.boolean(
            "skip_permissions",
            self.skip_permissions,
            d.skip_permissions,
        );
        w.string("name", &self.name, &d.name);
        w.string("avatar", &self.avatar, &d.avatar);
        w.string("host", &self.host, &d.host);
    }
}
