//! Testes de integração do `exodus-core` num binário só: um binário por
//! arquivo repetia o link de todas as dependências e enchia o disco.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

#[macro_use]
mod common;

mod git_branch_stash_sync;
mod git_history_conflict;
mod git_hostile_config;
mod git_partial;
mod git_pathspec;
mod git_stage_commit;
mod git_status_diff;
