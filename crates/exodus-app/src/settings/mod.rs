//! Configurações (PLAN §7.1, §7.3 e §7.5; DESIGN.md "Configurações").
//!
//! Sem GPUI (testado sem janela):
//! - [`store`]: o config ao vivo (lido uma vez, recarga pelo vigia, toda
//!   gravação pelo `ConfigWatcher::save`);
//! - [`themes`]: temas embutidos e os do Ghostty em `themes/`;
//! - [`look`]: fonte, cursor e tema que vão para os terminais;
//! - [`shortcuts`]: a lista da tela Atalhos;
//! - [`edit`]: cada controle da janela como uma mudança no config.
//!
//! Com GPUI: [`live`], o config como entidade observada pela casca, e os
//! globais que os terminais leem (mapa de atalhos e visual).

pub mod edit;
pub mod live;
pub mod look;
pub mod shortcuts;
pub mod store;
pub mod themes;
