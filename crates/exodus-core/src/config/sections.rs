//! Reading and writing of each `[section]` of the config.

use toml_edit::{ArrayOfTables, Item, Table, TableLike};

use super::fields::{Reader, Writer};
use super::model::{Appearance, CachedHost, Hosts, Notifications, Power, Sessions, Tabs, Terminal};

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
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.boolean("enabled", self.enabled, d.enabled);
        w.boolean("sound", self.sound, d.sound);
        w.boolean("only_unfocused", self.only_unfocused, d.only_unfocused);
    }
}

impl FileSection for Sessions {
    const NAME: &'static str = "sessions";

    fn read(r: &mut Reader<'_>) -> Self {
        let d = Self::default();
        Self {
            sort_sessions: r.choice("sort_sessions", d.sort_sessions),
            sort_tabs: r.choice("sort_tabs", d.sort_tabs),
            order: r.string_list("order"),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        let d = Self::default();
        w.choice("sort_sessions", self.sort_sessions, d.sort_sessions);
        w.choice("sort_tabs", self.sort_tabs, d.sort_tabs);
        w.string_list("order", &self.order);
    }
}

impl FileSection for Hosts {
    const NAME: &'static str = "hosts";

    fn read(r: &mut Reader<'_>) -> Self {
        let primary = r.string("primary", "");
        let cached = read_cached(r);
        Self {
            primary: Some(primary).filter(|p| !p.is_empty()),
            cached,
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        w.string("primary", self.primary.as_deref().unwrap_or(""), "");
        write_cached(w, &self.cached);
    }
}

fn read_cached(r: &mut Reader<'_>) -> Vec<CachedHost> {
    let Some(item) = r.item("cached") else {
        return Vec::new();
    };
    let mut entries: Vec<&dyn TableLike> = Vec::new();
    if let Some(tables) = item.as_array_of_tables() {
        entries.extend(tables.iter().map(|t| t as &dyn TableLike));
    } else if let Some(array) = item.as_array() {
        entries.extend(
            array
                .iter()
                .filter_map(|v| v.as_inline_table())
                .map(|t| t as &dyn TableLike),
        );
    } else {
        r.invalid("cached", "expected a list of tables");
        return Vec::new();
    }
    let hosts: Vec<CachedHost> = entries.into_iter().filter_map(cached_host).collect();
    hosts
}

fn cached_host(entry: &dyn TableLike) -> Option<CachedHost> {
    let text = |key: &str| entry.get(key)?.as_str().map(str::to_owned);
    Some(CachedHost {
        name: text("name")?,
        address: text("address")?,
        icon: text("icon"),
    })
}

fn write_cached(w: &mut Writer<'_>, hosts: &[CachedHost]) {
    let table = w.table();
    let current = table.get("cached").is_some().then(|| {
        let mut sink = Vec::new();
        let mut r = Reader::new(Some(&*table), "hosts", &mut sink);
        read_cached(&mut r)
    });
    if current.as_deref() == Some(hosts) || (current.is_none() && hosts.is_empty()) {
        return;
    }
    if hosts.is_empty() {
        table.remove("cached");
        return;
    }
    let mut array = ArrayOfTables::new();
    for host in hosts {
        let mut t = Table::new();
        t.insert("name", Item::Value(host.name.as_str().into()));
        t.insert("address", Item::Value(host.address.as_str().into()));
        if let Some(icon) = &host.icon {
            t.insert("icon", Item::Value(icon.as_str().into()));
        }
        array.push(t);
    }
    table.insert("cached", Item::ArrayOfTables(array));
}
