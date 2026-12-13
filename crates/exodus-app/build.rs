//! Compiles the UI text catalogs (`locales/*.toml`) into static tables.
//!
//! `en.toml` is the reference: every other catalog must have exactly its
//! keys, the same plural shape and the same `{placeholders}`. Any mismatch
//! fails the build, so a missing translation never reaches the screen. The
//! generated code is plain arrays indexed by key: looking up a text costs one
//! load, with no parsing, hashing or allocation at startup.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::Write as _;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table};

/// Reference catalog; its keys define the full set.
const REFERENCE: &str = "en";
/// Keys a plural table may have (CLDR categories used here).
const PLURAL_FORMS: [&str; 3] = ["zero", "one", "other"];

/// One catalog entry.
#[derive(Debug, PartialEq)]
enum Entry {
    Plain(String),
    Plural(BTreeMap<String, String>),
}

type Catalog = BTreeMap<String, Entry>;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = Path::new("locales");
    println!("cargo::rerun-if-changed=locales");
    let mut catalogs = BTreeMap::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            println!("cargo::rerun-if-changed={}", path.display());
            let tag = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("bad catalog file name")?
                .to_owned();
            let doc: DocumentMut = std::fs::read_to_string(&path)?.parse()?;
            let mut out = Catalog::new();
            flatten(doc.as_table(), "", &mut out).map_err(|e| format!("{tag}: {e}"))?;
            catalogs.insert(tag, out);
        }
    }
    let reference = catalogs
        .remove(REFERENCE)
        .ok_or("locales/en.toml is missing")?;
    for (tag, catalog) in &catalogs {
        check(&reference, catalog).map_err(|e| format!("locales/{tag}.toml: {e}"))?;
    }
    let mut ordered = vec![(REFERENCE.to_owned(), reference)];
    ordered.extend(catalogs);
    let out = std::env::var("OUT_DIR")?;
    std::fs::write(Path::new(&out).join("i18n_catalog.rs"), generate(&ordered)?)?;
    Ok(())
}

/// Walks nested tables into dotted keys.
fn flatten(table: &Table, prefix: &str, out: &mut Catalog) -> Result<(), String> {
    for (name, item) in table {
        let key = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}.{name}")
        };
        match item {
            Item::Value(v) => {
                let text = v
                    .as_str()
                    .ok_or_else(|| format!("{key}: expected a string"))?;
                out.insert(key, Entry::Plain(text.to_owned()));
            }
            Item::Table(t) if is_plural(t) => {
                let forms = t
                    .iter()
                    .map(|(k, v)| (k.to_owned(), v.as_str().unwrap_or_default().to_owned()))
                    .collect();
                out.insert(key, Entry::Plural(forms));
            }
            Item::Table(t) => flatten(t, &key, out)?,
            _ => return Err(format!("{key}: expected a string or a table")),
        }
    }
    Ok(())
}

/// A table with only plural forms (and at least `one` and `other`).
fn is_plural(t: &Table) -> bool {
    t.contains_key("one")
        && t.contains_key("other")
        && t.iter()
            .all(|(k, v)| PLURAL_FORMS.contains(&k) && v.as_str().is_some())
}

/// Same keys, same shape and same placeholders as the reference.
fn check(reference: &Catalog, catalog: &Catalog) -> Result<(), String> {
    let missing: Vec<&String> = reference
        .keys()
        .filter(|k| !catalog.contains_key(*k))
        .collect();
    let extra: Vec<&String> = catalog
        .keys()
        .filter(|k| !reference.contains_key(*k))
        .collect();
    if !missing.is_empty() || !extra.is_empty() {
        return Err(format!("missing keys {missing:?}, unknown keys {extra:?}"));
    }
    for (key, entry) in reference {
        let other = &catalog[key];
        if matches!(entry, Entry::Plain(_)) != matches!(other, Entry::Plain(_)) {
            return Err(format!(
                "{key}: plain text in one catalog, plural in the other"
            ));
        }
        if placeholders(entry) != placeholders(other) {
            return Err(format!("{key}: placeholders differ from en.toml"));
        }
    }
    Ok(())
}

/// The `{name}` placeholders used by an entry.
fn placeholders(entry: &Entry) -> BTreeSet<String> {
    let texts: Vec<&String> = match entry {
        Entry::Plain(s) => vec![s],
        Entry::Plural(forms) => forms.values().collect(),
    };
    let mut out = BTreeSet::new();
    for text in texts {
        let mut rest = text.as_str();
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else { break };
            out.insert(after[..end].to_owned());
            rest = &after[end + 1..];
        }
    }
    out
}

/// Rust source with the keys, the locale tags and one text table per locale.
fn generate(catalogs: &[(String, Catalog)]) -> Result<String, std::fmt::Error> {
    let reference = &catalogs[0].1;
    let n = reference.len();
    let mut s = String::new();
    writeln!(s, "/// Every key, sorted (binary search at compile time).")?;
    writeln!(s, "pub(crate) const KEYS: [&str; {n}] = [")?;
    for key in reference.keys() {
        writeln!(s, "  {key:?},")?;
    }
    writeln!(s, "];")?;
    writeln!(s, "/// Which keys are plural.")?;
    writeln!(s, "pub(crate) const PLURAL: [bool; {n}] = [")?;
    for entry in reference.values() {
        writeln!(s, "  {},", matches!(entry, Entry::Plural(_)))?;
    }
    writeln!(s, "];")?;
    writeln!(s, "/// Locale tags, the reference first.")?;
    writeln!(s, "pub(crate) const TAGS: [&str; {}] = [", catalogs.len())?;
    for (tag, _) in catalogs {
        writeln!(s, "  {tag:?},")?;
    }
    writeln!(s, "];")?;
    writeln!(
        s,
        "/// Texts per locale, in the order of `TAGS` and `KEYS`."
    )?;
    writeln!(
        s,
        "pub(crate) static TEXTS: [[Text; {n}]; {}] = [",
        catalogs.len()
    )?;
    for (_, catalog) in catalogs {
        writeln!(s, "  [")?;
        for entry in catalog.values() {
            match entry {
                Entry::Plain(t) => writeln!(s, "    Text::Plain({t:?}),")?,
                Entry::Plural(f) => writeln!(
                    s,
                    "    Text::Plural {{ zero: {:?}, one: {:?}, other: {:?} }},",
                    f.get("zero"),
                    f.get("one").map_or("", String::as_str),
                    f.get("other").map_or("", String::as_str),
                )?,
            }
        }
        writeln!(s, "  ],")?;
    }
    writeln!(s, "];")?;
    Ok(s)
}
