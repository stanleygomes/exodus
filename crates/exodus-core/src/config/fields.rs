//! Typed access to TOML tables: reading with validation, writing only what
//! differs from the default.

use std::fmt::Display;
use std::ops::RangeInclusive;

use toml_edit::{Item, TableLike, Value};

use super::warning::Warning;

/// An enum stored as one of a fixed set of strings.
pub trait Choice: Copy + PartialEq + 'static {
    /// Every variant with its TOML spelling.
    const ALL: &'static [(Self, &'static str)];

    /// The TOML spelling.
    fn text(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(v, _)| *v == self)
            .map_or("", |(_, t)| t)
    }

    /// Parse a TOML spelling.
    fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, t)| *t == text).map(|(v, _)| *v)
    }
}

/// Reads fields of one table, collecting warnings and the keys it consumed.
pub(super) struct Reader<'a> {
    table: Option<&'a dyn TableLike>,
    section: &'static str,
    warnings: &'a mut Vec<Warning>,
    seen: Vec<&'static str>,
}

impl<'a> Reader<'a> {
    pub(super) fn new(
        table: Option<&'a dyn TableLike>,
        section: &'static str,
        warnings: &'a mut Vec<Warning>,
    ) -> Self {
        Self {
            table,
            section,
            warnings,
            seen: Vec::new(),
        }
    }

    fn path(&self, key: &str) -> String {
        format!("{}.{key}", self.section)
    }

    /// The raw item, marking the key as known.
    pub(super) fn item(&mut self, key: &'static str) -> Option<&'a Item> {
        self.seen.push(key);
        self.table?.get(key)
    }

    pub(super) fn invalid(&mut self, key: &str, reason: &str) {
        let path = self.path(key);
        self.warnings.push(Warning::invalid(path, reason));
    }

    fn value(&mut self, key: &'static str) -> Option<&'a Value> {
        let item = self.item(key)?;
        if item.as_value().is_none() {
            self.invalid(key, "expected a plain value");
        }
        item.as_value()
    }

    pub(super) fn string(&mut self, key: &'static str, default: &str) -> String {
        match self.value(key) {
            None => default.to_owned(),
            Some(v) => v.as_str().map(str::to_owned).unwrap_or_else(|| {
                self.invalid(key, "expected a string");
                default.to_owned()
            }),
        }
    }

    pub(super) fn boolean(&mut self, key: &'static str, default: bool) -> bool {
        match self.value(key) {
            None => default,
            Some(v) => v.as_bool().unwrap_or_else(|| {
                self.invalid(key, "expected true or false");
                default
            }),
        }
    }

    pub(super) fn float(
        &mut self,
        key: &'static str,
        default: f64,
        range: RangeInclusive<f64>,
    ) -> f64 {
        let Some(v) = self.value(key) else {
            return default;
        };
        let number = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
        match number {
            Some(n) if range.contains(&n) => n,
            Some(_) => {
                self.out_of_range(key, range.start(), range.end());
                default
            }
            None => {
                self.invalid(key, "expected a number");
                default
            }
        }
    }

    pub(super) fn int(
        &mut self,
        key: &'static str,
        default: i64,
        range: RangeInclusive<i64>,
    ) -> i64 {
        let Some(v) = self.value(key) else {
            return default;
        };
        match v.as_integer() {
            Some(n) if range.contains(&n) => n,
            Some(_) => {
                self.out_of_range(key, range.start(), range.end());
                default
            }
            None => {
                self.invalid(key, "expected an integer");
                default
            }
        }
    }

    fn out_of_range(&mut self, key: &str, lo: impl Display, hi: impl Display) {
        self.invalid(key, &format!("must be between {lo} and {hi}"));
    }

    pub(super) fn choice<T: Choice>(&mut self, key: &'static str, default: T) -> T {
        let Some(v) = self.value(key) else {
            return default;
        };
        match v.as_str().and_then(T::parse) {
            Some(c) => c,
            None => {
                let all: Vec<&str> = T::ALL.iter().map(|(_, t)| *t).collect();
                self.invalid(key, &format!("expected one of {}", all.join(", ")));
                default
            }
        }
    }

    pub(super) fn string_list(&mut self, key: &'static str) -> Vec<String> {
        let Some(item) = self.item(key) else {
            return Vec::new();
        };
        let Some(array) = item.as_array() else {
            self.invalid(key, "expected a list of strings");
            return Vec::new();
        };
        let list: Vec<String> = array
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        if list.len() != array.len() {
            self.invalid(key, "expected a list of strings");
            return Vec::new();
        }
        list
    }

    /// Warn about every key of the table that was never read.
    pub(super) fn finish(self) {
        let Some(table) = self.table else { return };
        for (key, _) in table.iter() {
            if !self.seen.contains(&key) {
                self.warnings
                    .push(Warning::unknown(format!("{}.{key}", self.section)));
            }
        }
    }
}

/// Writes fields of one table; a field equal to its default is removed.
pub(super) struct Writer<'a> {
    table: &'a mut dyn TableLike,
}

impl<'a> Writer<'a> {
    pub(super) fn new(table: &'a mut dyn TableLike) -> Self {
        Self { table }
    }

    /// Set `key` to `value`, or drop it when `is_default`.
    pub(super) fn put(&mut self, key: &str, value: Value, is_default: bool) {
        if is_default {
            self.table.remove(key);
            return;
        }
        let plain = |v: &Value| v.clone().decorated("", "").to_string();
        match self.table.get_mut(key) {
            Some(Item::Value(old)) if plain(old) == plain(&value) => {}
            Some(Item::Value(old)) => {
                let decor = old.decor().clone();
                let mut new = value;
                *new.decor_mut() = decor;
                *old = new;
            }
            _ => {
                self.table.insert(key, Item::Value(value));
            }
        }
    }

    pub(super) fn string(&mut self, key: &str, value: &str, default: &str) {
        self.put(key, Value::from(value), value == default);
    }

    pub(super) fn boolean(&mut self, key: &str, value: bool, default: bool) {
        self.put(key, Value::from(value), value == default);
    }

    pub(super) fn float(&mut self, key: &str, value: f64, default: f64) {
        self.put(key, Value::from(value), value == default);
    }

    pub(super) fn int(&mut self, key: &str, value: i64, default: i64) {
        self.put(key, Value::from(value), value == default);
    }

    pub(super) fn choice<T: Choice>(&mut self, key: &str, value: T, default: T) {
        self.put(key, Value::from(value.text()), value == default);
    }

    pub(super) fn string_list(&mut self, key: &str, list: &[String]) {
        let array: toml_edit::Array = list.iter().map(String::as_str).collect();
        self.put(key, Value::Array(array), list.is_empty());
    }

    pub(super) fn table(&mut self) -> &mut dyn TableLike {
        self.table
    }
}
