//! Configurações (PLAN §7.1, §7.3 e §7.5; DESIGN.md "Configurações").
//!
//! Sem GPUI (testado sem janela):
//! - [`store`]: o config ao vivo (lido uma vez, recarga pelo vigia, toda
//!   gravação pelo `ConfigWatcher::save`);
//! - [`themes`]: temas embutidos e os do Ghostty em `themes/`;
//! - [`look`]: fonte, cursor e tema que vão para os terminais;
//! - [`shortcuts`]: a lista da tela Atalhos;
//! - [`import`]: a prévia do "Importar do VS Code";
//! - [`edit`]: cada controle da janela como uma mudança no config;
//! - [`host_form`]: linhas e formulário da tela Hosts.
//!
//! Com GPUI: [`hosts`] (a tela Hosts ligada à casca), [`live`] (o config como entidade observada pela casca) e
//! [`window`] (a janela de Configurações, uma página por categoria) com as
//! peças de [`widgets`] e o [`slider`].

pub mod edit;
pub mod host_form;
pub mod hosts;
pub mod import;
pub mod live;
pub mod look;
pub mod shortcuts;
pub mod slider;
pub mod store;
pub mod themes;
pub mod widgets;
pub mod window;
