//! Where VS Code and its forks keep `keybindings.json` on Linux.

use std::path::{Path, PathBuf};

/// An editor whose shortcuts can be imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VsCodeEditor {
    /// Microsoft's build (`~/.config/Code`).
    Code,
    /// The open-source build (`~/.config/Code - OSS`).
    CodeOss,
    /// `~/.config/VSCodium`.
    VsCodium,
    /// `~/.config/Cursor`.
    Cursor,
}

impl VsCodeEditor {
    /// Every editor, in the order shown.
    pub const ALL: [Self; 4] = [Self::Code, Self::CodeOss, Self::VsCodium, Self::Cursor];

    /// The name shown to the user.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Code => "VS Code",
            Self::CodeOss => "Code - OSS",
            Self::VsCodium => "VSCodium",
            Self::Cursor => "Cursor",
        }
    }

    /// The folder under the XDG config home.
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::CodeOss => "Code - OSS",
            Self::VsCodium => "VSCodium",
            Self::Cursor => "Cursor",
        }
    }
}

/// A `keybindings.json` found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// Whose file it is.
    pub editor: VsCodeEditor,
    /// The file.
    pub path: PathBuf,
}

/// The `keybindings.json` files that exist under `config_home` (the XDG
/// config home, `~/.config`), in [`VsCodeEditor::ALL`] order.
pub fn find_sources(config_home: &Path) -> Vec<Source> {
    VsCodeEditor::ALL
        .iter()
        .map(|editor| Source {
            editor: *editor,
            path: config_home
                .join(editor.folder())
                .join("User")
                .join("keybindings.json"),
        })
        .filter(|s| s.path.is_file())
        .collect()
}
