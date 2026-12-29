//! Behaviour tests of `threadlane-hub`, with the tests playing the runner
//! through `HubLink` (docs/milestone-1.md §3, §9).

mod common;

mod context;
mod control;
mod crash;
mod cycle;
mod decisions;
mod disk;
mod dreaming;
mod failures;
mod feed;
mod fencing;
mod github;
mod handler;
mod initiative;
mod live;
mod memory;
mod org;
mod overview;
mod permissions;
mod placement;
mod references;
mod run_loop;
mod sessions;
mod skill_import;
mod socket;
mod space_lead;
mod task_admin;
mod task_archive;
mod tasks;
mod timers;
mod tools;
mod triage;
mod version_retention;
mod worker_skills;

mod agents;
mod archive;
mod backend_cli;
