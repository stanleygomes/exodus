//! `[hosts]`: the [`HostCache`] of the `hosts` module, stored as `hash`
//! and one `[[hosts.cached]]` table per host, plus `this_machine_label`
//! (the name shown for this machine; empty = the hostname).
//!
//! `primary` (choosing another "home" server) is not supported: the home is
//! the server the app connects to (`--endpoint`, by default the local
//! socket). The key is reported as invalid and left in the file as is.
//!
//! Hosts go through JSON (their wire shape), so unknown fields survive the
//! round trip. TOML has no `null`: null values are left out.

use serde_json::{Map, Number, Value as Json};
use toml_edit::{Array, ArrayOfTables, InlineTable, Item, Table, TableLike, Value};

use super::fields::{Reader, Writer};
use super::sections::FileSection;
use crate::hosts::{Host, HostCache};

impl FileSection for HostCache {
    const NAME: &'static str = "hosts";

    fn read(r: &mut Reader<'_>) -> Self {
        if r.item("primary").is_some() {
            r.invalid(
                "primary",
                "não existe mais: o Rex principal é aquele em que o Exodus conecta \
                 (--endpoint; padrão, o socket local); ignorado",
            );
        }
        Self {
            hash: Some(r.string("hash", "")).filter(|s| !s.is_empty()),
            hosts: read_cached(r),
            this_machine_label: r.string("this_machine_label", "").trim().to_owned(),
        }
    }

    fn write(&self, w: &mut Writer<'_>) {
        w.string("hash", self.hash.as_deref().unwrap_or(""), "");
        w.string("this_machine_label", &self.this_machine_label, "");
        write_cached(w, &self.hosts);
    }
}

fn read_cached(r: &mut Reader<'_>) -> Vec<Host> {
    let Some(item) = r.item("cached") else {
        return Vec::new();
    };
    let entries: Vec<&dyn TableLike> = if let Some(tables) = item.as_array_of_tables() {
        tables.iter().map(|t| t as &dyn TableLike).collect()
    } else if let Some(array) = item.as_array() {
        let inline = array.iter().filter_map(Value::as_inline_table);
        inline.map(|t| t as &dyn TableLike).collect()
    } else {
        r.invalid("cached", "esperava uma lista de tabelas");
        return Vec::new();
    };
    let hosts: Vec<Host> = entries
        .into_iter()
        .filter_map(|t| serde_json::from_value(table_to_json(t)).ok())
        .collect();
    if hosts.len() != entries_len(item) {
        r.invalid("cached", "hosts sem nome ou endereço foram pulados");
    }
    hosts
}

fn entries_len(item: &Item) -> usize {
    item.as_array_of_tables()
        .map(ArrayOfTables::len)
        .or_else(|| item.as_array().map(Array::len))
        .unwrap_or(0)
}

fn write_cached(w: &mut Writer<'_>, hosts: &[Host]) {
    if w.keeps("cached") {
        return;
    }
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
        if let Ok(Json::Object(fields)) = serde_json::to_value(host) {
            for (key, value) in fields {
                if let Some(v) = json_to_toml(value) {
                    t.insert(&key, Item::Value(v));
                }
            }
        }
        array.push(t);
    }
    table.insert("cached", Item::ArrayOfTables(array));
}

fn table_to_json(table: &dyn TableLike) -> Json {
    let fields = table.iter().filter_map(|(k, item)| {
        let value = item
            .as_value()
            .map(toml_to_json)
            .or_else(|| item.as_table_like().map(table_to_json))?;
        Some((k.to_owned(), value))
    });
    Json::Object(fields.collect::<Map<_, _>>())
}

fn toml_to_json(value: &Value) -> Json {
    match value {
        Value::String(s) => Json::String(s.value().clone()),
        Value::Integer(i) => Json::from(*i.value()),
        Value::Float(f) => Number::from_f64(*f.value()).map_or(Json::Null, Json::Number),
        Value::Boolean(b) => Json::Bool(*b.value()),
        Value::Datetime(d) => Json::String(d.value().to_string()),
        Value::Array(a) => Json::Array(a.iter().map(toml_to_json).collect()),
        Value::InlineTable(t) => table_to_json(t),
    }
}

fn json_to_toml(value: Json) -> Option<Value> {
    Some(match value {
        Json::Null => return None,
        Json::Bool(b) => b.into(),
        Json::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64()?.into(),
        },
        Json::String(s) => s.into(),
        Json::Array(items) => Value::Array(items.into_iter().filter_map(json_to_toml).collect()),
        Json::Object(fields) => {
            let mut t = InlineTable::new();
            for (k, v) in fields {
                if let Some(v) = json_to_toml(v) {
                    t.insert(&k, v);
                }
            }
            Value::InlineTable(t)
        }
    })
}
