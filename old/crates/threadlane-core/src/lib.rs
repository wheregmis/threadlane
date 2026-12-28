//! Threadlane's domain vocabulary and the component interfaces of Plan.md §3.4.
//!
//! Nothing here touches a database, a network, or a process. Concrete
//! implementations live in their own crates; fakes for tests live in
//! `threadlane-testkit`.

pub mod adapters;
pub mod admission;
pub mod attachment;
pub mod backend;
pub mod cli_update;
pub mod client;
pub mod codex_policy;
pub mod forge;
pub mod github;
pub mod ids;
pub mod link;
pub mod live;
pub mod memory;
pub mod model;
pub mod recurrence;
pub mod reference;
pub mod runtime;
pub mod skill_import;
pub mod store;
pub mod time;
pub mod tools;
pub mod triage;
pub mod work;
pub mod worker_skills;
pub mod workspace;
