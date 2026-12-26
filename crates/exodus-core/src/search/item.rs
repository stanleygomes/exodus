//! Searchable items and their fields.

/// What an item is; decides its group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    /// A terminal tab.
    Tab,
    /// A session.
    Session,
    /// A note.
    Note,
    /// Something the app does (new session, reopen a tab...).
    Command,
    /// A setting that can be changed from the search.
    Setting,
}

/// Which field of an item matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Tab or session name.
    Name,
    /// Tab title or note title.
    Title,
    /// Working folder of a tab.
    Folder,
    /// Agent running in a tab.
    Agent,
    /// Session a tab belongs to.
    Session,
    /// Host name.
    Host,
    /// Note body.
    Content,
    /// Other words that find a command or setting (synonyms, the name in
    /// another language, the name without accents).
    Keywords,
}

/// Note bodies are indexed up to this many bytes.
const MAX_CONTENT: usize = 8 * 1024;

/// One searchable text.
#[derive(Debug, Clone)]
pub struct Field {
    pub(super) kind: FieldKind,
    pub(super) text: String,
    /// Same byte layout as `text`, lowercased char by char.
    pub(super) lower: String,
    /// Bloom of the characters in `lower` (see [`char_bit`]).
    pub(super) mask: u64,
    /// Weight in tenths (30 = x3).
    pub(super) weight: u32,
    /// Subsequence ("fuzzy") matching allowed.
    loose: bool,
}

impl Field {
    fn new(kind: FieldKind, text: &str, weight: u32) -> Self {
        let lower = lowercase(text);
        let mask = lower.chars().fold(0, |m, c| m | char_bit(c));
        Self {
            kind,
            text: text.to_owned(),
            lower,
            mask,
            weight,
            loose: !matches!(kind, FieldKind::Content | FieldKind::Keywords),
        }
    }

    /// A field matched only by prefix or inside a word: command names
    /// are short phrases, and a subsequence across their words matches
    /// almost any short query.
    fn exact(kind: FieldKind, text: &str, weight: u32) -> Self {
        Self {
            loose: false,
            ..Self::new(kind, text, weight)
        }
    }

    /// Fuzzy (subsequence) matching is off for long free text, keyword
    /// lists and command names (any of them has almost every short query
    /// as a subsequence).
    pub(super) fn fuzzy(&self) -> bool {
        self.loose
    }
}

/// Data of a tab, as the app knows it.
#[derive(Debug, Clone, Default)]
pub struct TabInfo {
    /// Stable ID the app uses to open it.
    pub id: String,
    /// Tab name.
    pub name: String,
    /// Title set by the program in the terminal.
    pub title: String,
    /// Working folder.
    pub folder: String,
    /// Agent running here, if any.
    pub agent: Option<String>,
    /// Session it belongs to.
    pub session: String,
    /// Host it runs on.
    pub host: String,
    /// True if the tab asks for the user's attention.
    pub attention: bool,
}

/// A searchable thing.
#[derive(Debug, Clone)]
pub struct Item {
    id: String,
    kind: ItemKind,
    boost: u32,
    mask: u64,
    pub(super) fields: Vec<Field>,
}

impl Item {
    fn build(id: &str, kind: ItemKind, boost: u32, fields: Vec<Field>) -> Self {
        let mask = fields.iter().fold(0, |m, f| m | f.mask);
        let fields = fields.into_iter().filter(|f| !f.text.is_empty()).collect();
        Self {
            id: id.to_owned(),
            kind,
            boost,
            mask,
            fields,
        }
    }

    /// A tab: name, title, folder, agent, session and host.
    pub fn tab(tab: &TabInfo) -> Self {
        let boost = u32::from(tab.agent.is_some()) * 4 + u32::from(tab.attention) * 4;
        let agent = tab.agent.as_deref().unwrap_or_default();
        let fields = vec![
            Field::new(FieldKind::Name, &tab.name, 30),
            Field::new(FieldKind::Title, &tab.title, 30),
            Field::new(FieldKind::Folder, &tab.folder, 20),
            Field::new(FieldKind::Agent, agent, 20),
            Field::new(FieldKind::Session, &tab.session, 15),
            Field::new(FieldKind::Host, &tab.host, 15),
        ];
        Self::build(&tab.id, ItemKind::Tab, boost, fields)
    }

    /// A session: name and host.
    pub fn session(id: &str, name: &str, host: &str) -> Self {
        let fields = vec![
            Field::new(FieldKind::Name, name, 30),
            Field::new(FieldKind::Host, host, 15),
        ];
        Self::build(id, ItemKind::Session, 0, fields)
    }

    /// A note: title and content (first 8 KiB).
    pub fn note(id: &str, title: &str, content: &str) -> Self {
        let mut end = content.len().min(MAX_CONTENT);
        while !content.is_char_boundary(end) {
            end -= 1;
        }
        let fields = vec![
            Field::new(FieldKind::Title, title, 30),
            Field::new(FieldKind::Content, &content[..end], 10),
        ];
        Self::build(id, ItemKind::Note, 0, fields)
    }

    /// A command: its name and other words that find it.
    pub fn command(id: &str, name: &str, keywords: &str) -> Self {
        Self::build(id, ItemKind::Command, 0, action_fields(name, keywords))
    }

    /// A setting: its name and other words that find it.
    pub fn setting(id: &str, name: &str, keywords: &str) -> Self {
        Self::build(id, ItemKind::Setting, 0, action_fields(name, keywords))
    }

    /// ID given at creation.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Kind of item.
    pub fn kind(&self) -> ItemKind {
        self.kind
    }

    pub(super) fn boost(&self) -> u32 {
        self.boost
    }

    pub(super) fn mask(&self) -> u64 {
        self.mask
    }
}

/// Lowercases char by char, keeping the byte layout (a char whose lowercase
/// has a different length stays as it is) so byte ranges map back.
/// Name and keywords of a command or setting; the keywords also carry
/// both without accents, so `sessao` finds `Sessão`.
fn action_fields(name: &str, keywords: &str) -> Vec<Field> {
    let words = format!("{keywords} {}", fold(&format!("{name} {keywords}")));
    vec![
        Field::exact(FieldKind::Name, name, 30),
        Field::exact(FieldKind::Keywords, words.trim(), 15),
    ]
}

/// The text without the accents of Latin letters (`ação` → `acao`).
fn fold(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ç' => 'c',
            'Ç' => 'C',
            'ñ' => 'n',
            'Ñ' => 'N',
            other => other,
        })
        .collect()
}

pub(super) fn lowercase(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
                _ => c,
            }
        })
        .collect()
}

/// One bit per character (hashed into 64) for the quick reject.
pub(super) fn char_bit(c: char) -> u64 {
    1 << (u32::from(c) % 64)
}
