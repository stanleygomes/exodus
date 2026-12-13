//! O compositor Wayland anuncia um protocolo de desfoque? Lê a lista de
//! globais numa conexão própria e curta (a do GPUI não expõe isso).

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

/// Interfaces que o GPUI usa para pedir o desfoque.
pub const BLUR_INTERFACES: [&str; 2] = [
    "ext_background_effect_manager_v1",
    "org_kde_kwin_blur_manager",
];

/// O primeiro protocolo de desfoque da lista de globais.
#[must_use]
pub fn pick<'a>(globals: impl IntoIterator<Item = &'a str>) -> Option<String> {
    globals
        .into_iter()
        .find(|g| BLUR_INTERFACES.contains(g))
        .map(str::to_owned)
}

struct Registry;

impl Dispatch<WlRegistry, GlobalListContents> for Registry {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// O protocolo de desfoque do compositor; `None` sem Wayland ou sem
/// protocolo (X11, GNOME sem extensão).
#[must_use]
pub fn blur_protocol() -> Option<String> {
    let conn = Connection::connect_to_env().ok()?;
    let (globals, _queue) = registry_queue_init::<Registry>(&conn).ok()?;
    globals
        .contents()
        .with_list(|list| pick(list.iter().map(|g| g.interface.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acha_o_protocolo_na_lista() {
        assert_eq!(pick(["wl_compositor", "xdg_wm_base"]), None);
        assert_eq!(
            pick(["wl_shm", "org_kde_kwin_blur_manager"]).as_deref(),
            Some("org_kde_kwin_blur_manager")
        );
        assert!(pick(["ext_background_effect_manager_v1"]).is_some());
    }
}
