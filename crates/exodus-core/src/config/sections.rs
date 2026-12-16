//! Reading and writing of each `[section]` of the config.

use super::fields::{Reader, Writer};
use super::model::{Appearance, Notifications, Panel, Power, Sessions, Tabs, Terminal};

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
            glass: r.choice("glass", d.glass),
            glass_intensity: r.int("glass_intensity", 12, 0..=20) as u8,
            language: r.string("language", &d.language),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.choice("mode", self.mode, d.mode);
        w.string("light_theme", &self.light_theme, &d.light_theme);
        w.string("dark_theme", &self.dark_theme, &d.dark_theme);
        w.choice("glass", self.glass, d.glass);
        let (v, dv) = (
            i64::from(self.glass_intensity),
            i64::from(d.glass_intensity),
        );
        w.int("glass_intensity", v, dv);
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

impl FileSection for Notifications {
    const NAME: &'static str = "notifications";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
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

impl FileSection for Sessions {
    const NAME: &'static str = "sessions";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            sort_sessions: r.choice("sort_sessions", d.sort_sessions),
            sort_tabs: r.choice("sort_tabs", d.sort_tabs),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.choice("sort_sessions", self.sort_sessions, d.sort_sessions);
        w.choice("sort_tabs", self.sort_tabs, d.sort_tabs);
    }
}

impl FileSection for Panel {
    const NAME: &'static str = "panel";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        let range = i64::from(Self::MIN_WIDTH)..=i64::from(Self::MAX_WIDTH);
        Self {
            width: u16::try_from(r.int("width", i64::from(d.width), range)).unwrap_or(d.width),
            tab: r.choice("tab", d.tab),
            card: r.choice("card", d.card),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.int("width", i64::from(self.width), i64::from(d.width));
        w.choice("tab", self.tab, d.tab);
        w.choice("card", self.card, d.card);
    }
}
