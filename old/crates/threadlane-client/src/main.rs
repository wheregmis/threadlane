//! `threadlane`: the command-line client. See `docs/milestone-1.md` §7.
//!
//! A thin layer over [`ClientCore`]: parse, call the core, print.

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::Context as _;
use clap::{ArgGroup, Parser, Subcommand};
use threadlane_client::{ClientCore, ClientDirs, SpaceFeedItem};
use threadlane_core::client::{ApiError, OperationsRequest, OrgRequest};
use threadlane_core::model::{AnsweredBy, BackendKind, Mode, OutboxKind};
use threadlane_core::model::{
    PrWatch, Recurrence, Rule, Timer, TimerCreator, TimerStatus, Weekday,
};
use threadlane_core::time::{Clock as _, SystemClock};
use threadlane_hub::cli;
use threadlane_hub::service::{
    Home, Registry, adopt_space, new_space, remove_space, running_service,
};

/// Talk to your Threadlane hubs.
#[derive(Debug, Parser)]
#[command(name = "threadlane", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run Threadlane on this computer: the service that hosts your spaces.
    Hub {
        #[command(subcommand)]
        command: HubCommand,
    },
    /// Make, list, adopt, invite to and join spaces.
    Space {
        #[command(subcommand)]
        command: SpaceCommand,
    },
    /// The workers of each space.
    Worker {
        #[command(subcommand)]
        command: WorkerCommand,
    },
    /// Show each paired hub: space, ceiling, reachable or not.
    Status,
    /// List the projects of a space.
    Projects {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// List archived projects.
        #[arg(long)]
        archived: bool,
    },
    /// Create, pause, archive or delete projects.
    Project {
        #[command(subcommand)]
        command: ProjectCommand,
    },
    /// Register repositories.
    Repo {
        #[command(subcommand)]
        command: RepoCommand,
    },
    /// List the repositories of a project.
    Repos {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// List the agents of a space.
    Agents {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Create agents.
    Agent {
        #[command(subcommand)]
        command: AgentCommand,
    },
    /// List the agents bound to a project and their modes.
    Bindings {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Set an agent's mode in a project, binding it there if it is not yet.
    Mode {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// The agent's name.
        agent: String,
        /// off, on_request, assisted, autonomous, or follow (the project's
        /// mode).
        #[arg(value_parser = own_mode)]
        mode: OwnMode,
    },
    /// Send a message to a project's lead, or to a task, and wait for the
    /// reply.
    Send {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// A task (T-0001) to send to instead of the lead. While a decision
        /// is open in it, the message declines it with this as the note.
        #[arg(long, value_name = "TASK", conflicts_with = "project")]
        task: Option<String>,
        /// Return after the acknowledgement instead of waiting for a reply.
        #[arg(long)]
        no_wait: bool,
        /// How long to wait for a reply, in seconds.
        #[arg(long, value_name = "SECS", default_value_t = 120)]
        timeout: u64,
        /// The message; several words are joined with spaces.
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
    },
    /// List the decisions waiting on you, in every paired space or in one.
    #[command(args_conflicts_with_subcommands = true)]
    Decisions {
        /// Only this space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        #[command(subcommand)]
        command: Option<DecisionsCommand>,
    },
    /// Answer a decision with one of its options.
    Answer {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// A note for the agent, for example why you decline.
        #[arg(long)]
        note: Option<String>,
        /// Also allow calls like this one from now on: a standing rule for
        /// this tool and target that covers every agent in the project.
        #[arg(long)]
        always: bool,
        /// The decision, for example D-0012.
        decision: String,
        /// The option, for example approve or decline.
        option: String,
    },
    /// Ask a hub for a new one-time join code, for pairing another client.
    #[command(hide = true)]
    PairCode {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// List the clients a hub has admitted.
    #[command(hide = true)]
    Clients {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Revoke a client at a hub; its connections close at once.
    #[command(hide = true)]
    Revoke {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The client's name, as `threadlane clients` lists it.
        name: String,
    },
    /// Show new messages, decisions, and notices from a space.
    Feed {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Keep waiting for new items until interrupted.
        #[arg(long)]
        follow: bool,
        /// Show the whole feed, not only what is new.
        #[arg(long)]
        from_start: bool,
        /// Show items without changing the saved feed position.
        #[arg(long)]
        peek: bool,
    },
    /// List the routines and follow-ups of a project that have not ended.
    Routines {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Add, pause, resume, and cancel routines.
    Routine {
        #[command(subcommand)]
        command: RoutineCommand,
    },
    /// Cancel tasks, or retry failed ones.
    Task {
        #[command(subcommand)]
        command: TaskCommand,
    },
    /// Set the highest mode any agent may have in a project.
    Ceiling {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// Set the space's own ceiling instead, which caps every project's.
        #[arg(long, conflicts_with = "project")]
        space_wide: bool,
        /// off, on_request, assisted, or autonomous; for a project, at most
        /// the space's.
        mode: Mode,
    },
    /// List the standing rules of a project, or of every project.
    Rules {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Only this project.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Revoke standing rules.
    Rule {
        #[command(subcommand)]
        command: RuleCommand,
    },
    /// Set the number of shared run slots on a machine.
    AtOnce {
        #[arg(short, long)]
        space: Option<String>,
        /// Machine ID in this space.
        machine: i64,
        #[arg(value_parser = clap::value_parser!(u32).range(1..))]
        slots: u32,
    },
    /// Pause new tasks on a paired worker in one space. Its current run
    /// finishes, and it stays paired.
    #[command(hide = true)]
    PauseWorker {
        #[arg(short, long)]
        space: Option<String>,
        /// Machine ID in this space.
        machine: i64,
    },
    /// Let a paused worker take new tasks again.
    #[command(hide = true)]
    ResumeWorker {
        #[arg(short, long)]
        space: Option<String>,
        /// Machine ID in this space.
        machine: i64,
    },
    /// Read or change space delivery pacing.
    Pacing {
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        /// Maximum non-urgent deliveries per hour.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        rate: Option<u32>,
        /// Daily quiet hours as HH:MM-HH:MM.
        #[arg(long, requires = "zone")]
        quiet: Option<String>,
        /// Named time zone for quiet hours, for example America/Toronto.
        #[arg(long, requires = "quiet")]
        zone: Option<String>,
        /// Minutes to collect low-urgency deliveries into one digest.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        digest: Option<u32>,
        /// Turn off delivery pacing.
        #[arg(long, conflicts_with_all = ["rate", "quiet", "digest"])]
        off: bool,
    },
    /// Interrupt a project's lead or a task and retain its work.
    Stop(LaneArgs),
    /// Resume a stopped lead or task.
    Resume(LaneArgs),
    #[command(flatten)]
    Operations(OperationsCommand),
    /// Set the project's dreaming cadence.
    Dreaming {
        /// off, daily HH:MM, or every Nh.
        #[arg(required = true, num_args = 1..=2)]
        cadence: Vec<String>,
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        /// The project, or General if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
}

#[derive(Debug, clap::Args)]
struct LaneArgs {
    /// The space (paired hub name).
    #[arg(short, long)]
    space: Option<String>,
    /// The project; the General project if left out.
    #[arg(short, long, conflicts_with = "task")]
    project: Option<String>,
    /// A task ID, such as T-0001.
    #[arg(long)]
    task: Option<String>,
}

impl LaneArgs {
    fn target(&self) -> anyhow::Result<threadlane_core::client::LaneTarget> {
        use threadlane_core::client::LaneTarget;
        Ok(match &self.task {
            Some(task) => LaneTarget::Task {
                task: threadlane_core::ids::TaskId::parse(task)
                    .ok_or_else(|| anyhow::anyhow!("{task:?} is not a task id like T-0001"))?,
            },
            None => LaneTarget::Lead {
                project: self.project.clone(),
            },
        })
    }
}

#[derive(Debug, Subcommand)]
enum TaskCommand {
    /// Cancel a task, and the tasks that wait on it; the lead hears of it.
    Cancel {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The task, for example T-0001.
        task: String,
    },
    /// Queue a failed task again, continuing from the work on its branch.
    Retry {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The task, for example T-0001.
        task: String,
    },
    /// Archive a finished task: it leaves the board and lists but can still
    /// be found and opened. Nothing is deleted.
    Archive {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The task, for example T-0001.
        task: String,
    },
    /// Put an archived task back on the board and lists.
    Unarchive {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The task, for example T-0001.
        task: String,
    },
}

#[derive(Debug, Subcommand)]
enum DecisionsCommand {
    /// Count closed decisions by project, tool, and who answered.
    Stats {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// How many days back to count.
        #[arg(long, default_value_t = 7)]
        days: u32,
    },
}

#[derive(Debug, Subcommand)]
enum RuleCommand {
    /// Revoke a standing rule; calls it allowed ask again.
    Revoke {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane rules` lists it.
        rule: String,
    },
}

#[derive(Debug, Subcommand)]
enum ProjectCommand {
    /// Create a project; it gets the lead at once.
    Add {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project's name, unique in the space.
        name: String,
        /// What the project is about.
        #[arg(long, default_value = "")]
        description: String,
    },
    /// Pause a project: none of its work starts until it is resumed.
    Pause {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project's name.
        name: String,
    },
    /// Resume a paused project.
    Resume {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project's name.
        name: String,
    },
    /// Archive an idle project, keeping its history and repositories.
    Archive {
        #[arg(short, long)]
        space: Option<String>,
        name: String,
    },
    /// Restore an archived project.
    Unarchive {
        #[arg(short, long)]
        space: Option<String>,
        name: String,
    },
    /// Permanently delete a project and its local data.
    Delete {
        #[arg(long)]
        space: Option<String>,
        name: String,
        /// Skip the prompt by supplying the exact project name.
        #[arg(long, value_name = "NAME")]
        yes: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum RepoCommand {
    /// Register a repository in a project; tasks name it to work in it.
    Add {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// The default branch tasks start from; `main` if left out.
        #[arg(long)]
        branch: Option<String>,
        /// The repository's name in the project.
        name: String,
        /// Where `git` clones it from; it must be new to the space.
        remote: String,
    },
    /// Change the branch new tasks start from and open pull requests against.
    SetBranch {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// The repository's name in the project.
        name: String,
        /// The new default branch, for example `main`.
        branch: String,
    },
}

#[derive(Debug, Subcommand)]
enum AgentCommand {
    /// List bindable personal skills on the hub.
    Skills {
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Create an agent, from scratch or from a template.
    Add {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The agent's name, unique in the space; the template's if left out.
        #[arg(required_unless_present = "template")]
        name: Option<String>,
        /// The agent's name, the same as the positional one.
        #[arg(long = "name", conflicts_with = "name")]
        named: Option<String>,
        /// Start from this template (see `agent templates`); the options
        /// below replace its values when given.
        #[arg(long)]
        template: Option<String>,
        /// Its role, for example `reviewer`; the template's id if left out.
        #[arg(long, required_unless_present = "template")]
        role: Option<String>,
        /// Its instructions.
        #[arg(long)]
        instructions: Option<String>,
        /// The backends it may use, in order of preference, for example
        /// claude,codex,antigravity,opencode; any if left out.
        #[arg(long = "backend", value_delimiter = ',')]
        backends: Vec<BackendKind>,
        /// A model for one backend. May be repeated.
        #[arg(long = "model", value_name = "BACKEND=MODEL", value_parser = backend_model)]
        models: Vec<(String, String)>,
        /// Replace the profile's skill list. Repeat for multiple skills.
        #[arg(long = "skill", value_name = "BACKEND=NAME", value_parser = backend_skill)]
        skills: Vec<threadlane_core::model::SkillBinding>,
        /// Attach space skill playbooks by slug. Repeat for multiple playbooks.
        #[arg(long = "playbook", value_name = "SLUG")]
        playbooks: Vec<String>,
    },
    /// Change an agent; options left out keep their value. It applies from
    /// the agent's next run.
    Edit {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The agent's current name.
        agent: String,
        /// Its new name.
        #[arg(long)]
        name: Option<String>,
        /// Its new role.
        #[arg(long)]
        role: Option<String>,
        /// Its new instructions.
        #[arg(long, conflicts_with = "instructions_file")]
        instructions: Option<String>,
        /// Read its new instructions from this file.
        #[arg(long, value_name = "PATH")]
        instructions_file: Option<PathBuf>,
        /// The backends it may use, in order of preference, for example
        /// claude,codex,antigravity,opencode.
        #[arg(long = "backend", value_delimiter = ',')]
        backends: Option<Vec<String>>,
        /// A model for one backend, as BACKEND=MODEL; an empty model goes
        /// back to the backend's default. May be repeated.
        #[arg(long = "model", value_name = "BACKEND=MODEL", value_parser = backend_model)]
        models: Vec<(String, String)>,
        /// Replace the profile's skill list. Repeat for multiple skills.
        #[arg(long = "skill", value_name = "BACKEND=NAME", value_parser = backend_skill)]
        skills: Vec<threadlane_core::model::SkillBinding>,
        /// Remove every explicit skill binding.
        #[arg(long, conflicts_with = "skills")]
        clear_skills: bool,
        /// Replace the profile's space skill playbook slugs. Repeat for multiple.
        #[arg(long = "playbook", value_name = "SLUG")]
        playbooks: Vec<String>,
        /// Remove every attached space skill playbook.
        #[arg(long, conflicts_with = "playbooks")]
        clear_playbooks: bool,
    },
    /// Delete an agent with its bindings and standing rules, after you type
    /// its name. Finished tasks keep its name.
    Delete {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        name: String,
        /// Skip the prompt by supplying the exact agent name.
        #[arg(long, value_name = "NAME")]
        yes: Option<String>,
    },
    /// List the starter agents the hub offers.
    Templates {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum HubCommand {
    /// Start Threadlane on this computer in the background, if it isn't
    /// running. It hosts every space made or adopted here.
    Start,
    /// Run Threadlane on this computer in the foreground, for launchd,
    /// systemd and tests.
    Run,
    /// Stop Threadlane on this computer. Every space releases its runs.
    Stop,
    /// Whether Threadlane runs on this computer, and its spaces.
    Status,
    /// Check the database of every space here, or of one, while stopped.
    Check {
        /// Only this space.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Keep Threadlane running in the background, and start it after a
    /// reboot (a launchd agent on macOS, a systemd user unit elsewhere).
    Install,
    /// Undo `threadlane hub install`; Threadlane stops.
    Uninstall,
    /// Run an old `threadlane-hub` command line.
    #[command(hide = true)]
    Legacy {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Pair a hub by its data directory (meaning <dir>/hub.sock) or socket.
    #[command(hide = true)]
    Add {
        /// The name to show its space under.
        name: String,
        /// The hub's data directory or socket file.
        path: PathBuf,
    },
    /// Pair a hub over iroh with a join code it gave.
    #[command(hide = true)]
    Join {
        /// The name to show its space under.
        name: String,
        /// The join code, from the hub's first start or `threadlane pair-code`.
        code: String,
    },
    /// List the paired hubs.
    #[command(hide = true)]
    List,
    /// Forget a hub.
    #[command(hide = true)]
    Remove {
        /// The hub's name.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum SpaceCommand {
    /// Make a space on this computer. A running service starts it at once.
    New {
        /// Its name, for example work.
        name: String,
    },
    /// List the spaces of this computer and the ones paired from elsewhere.
    List,
    /// Host an existing hub data directory here, where it is. Stop the hub
    /// running in it first.
    Adopt {
        /// The hub's data directory.
        dir: PathBuf,
        /// The space's name; its own name if left out.
        #[arg(long)]
        name: Option<String>,
    },
    /// A one-time code for an app on another computer to join a space.
    Invite {
        /// The space; may be left out if there is only one. Give it more
        /// than once for one code that joins several spaces.
        #[arg(short, long)]
        space: Vec<String>,
    },
    /// Move a space of this computer to the primary: writes it to an archive
    /// and stops running it here. Stop Threadlane first.
    Export {
        space: String,
        /// The archive to write; `SPACE.tlspace` here if left out.
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// On the primary: add the space in an archive from `threadlane space export`.
    Import {
        file: PathBuf,
        /// The name to give it here; its own name if left out.
        #[arg(long)]
        name: Option<String>,
    },
    /// Join a space, or several, with a code from `threadlane space invite`.
    Join {
        /// The join code.
        code: String,
        /// The name to show it under here; the space's own name if left out.
        #[arg(long)]
        name: Option<String>,
    },
    /// Forget a space paired from elsewhere. The space itself is untouched.
    Forget {
        /// The space.
        space: String,
    },
    /// Delete a space of this computer, with its tasks and history. You are
    /// asked to type its name.
    Delete {
        /// The space.
        space: String,
    },
    /// List the apps a space has admitted.
    Clients {
        /// The space; may be left out if there is only one.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Revoke an app; its connections close at once.
    Revoke {
        /// The space; may be left out if there is only one.
        #[arg(short, long)]
        space: Option<String>,
        /// The app's name, as `threadlane space clients` lists it.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum WorkerCommand {
    /// Make a one-time code that lets another computer work for a space.
    Invite {
        /// The space; may be left out if there is only one. Give it more
        /// than once for one code that joins several spaces.
        #[arg(short, long)]
        space: Vec<String>,
        /// Only this project; left out, the worker takes any project that
        /// isn't pinned to another worker.
        #[arg(short, long)]
        project: Option<String>,
        /// Someone else's computer: it may only work on the one project.
        #[arg(long, requires = "project")]
        guest: bool,
    },
    /// On a worker computer: join a primary with the code it gave you. The
    /// service on this computer then runs the tasks of each space in it.
    Join {
        /// The code from `threadlane worker invite`.
        code: String,
    },
    /// On a worker computer: let the service run a worker that an older
    /// `threadlane-hub worker join` set up in DIR.
    Adopt { dir: PathBuf },
    /// On a worker computer: stop working for a space. The worktrees stay.
    Leave {
        /// The membership, as `threadlane hub status` shows it.
        id: String,
    },
    /// List the workers of each space, or of one.
    List {
        /// Only this space.
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Pause new tasks on a worker in one space. Its current run finishes.
    Pause {
        #[arg(short, long)]
        space: Option<String>,
        /// The machine's number, as `threadlane worker list` shows it.
        machine: i64,
    },
    /// Let a paused worker take new tasks again.
    Resume {
        #[arg(short, long)]
        space: Option<String>,
        /// The machine's number, as `threadlane worker list` shows it.
        machine: i64,
    },
    /// Remove a worker from one space. Its worktrees stay where they are.
    Remove {
        #[arg(short, long)]
        space: Option<String>,
        /// The machine's number, as `threadlane worker list` shows it.
        machine: i64,
    },
}

#[derive(Debug, Subcommand)]
enum RoutineCommand {
    /// Add a routine of yours: the project's lead is woken with the
    /// instruction on a cadence, as work you asked for.
    #[command(group(ArgGroup::new("cadence").required(true)))]
    Add {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// The project; the General project if left out.
        #[arg(short, long)]
        project: Option<String>,
        /// Every so long: minutes, or with a unit, for example 90m or 2h.
        #[arg(long, group = "cadence", value_name = "INTERVAL", value_parser = parse_every)]
        every: Option<u32>,
        /// Every day at this local time.
        #[arg(long, group = "cadence", value_name = "HH:MM", value_parser = parse_time)]
        daily: Option<(u8, u8)>,
        /// On these days, for example mon,wed,fri, at the time of --at.
        #[arg(long, group = "cadence", value_delimiter = ',', requires = "at")]
        weekdays: Vec<Weekday>,
        /// The local time for --weekdays.
        #[arg(long, value_name = "HH:MM", value_parser = parse_time, requires = "weekdays")]
        at: Option<(u8, u8)>,
        /// The time zone, for example Europe/Berlin; this computer's if left out.
        #[arg(long)]
        zone: Option<String>,
        /// Skip an automatic run if more than this many minutes late (1–1440).
        /// Without this option, catch up once after downtime.
        #[arg(long, value_name = "MINUTES")]
        skip_after_minutes: Option<u16>,
        /// The instruction; several words are joined with spaces.
        #[arg(required = true, trailing_var_arg = true)]
        instruction: Vec<String>,
    },
    /// Pause a routine or follow-up; it fires nothing until resumed.
    Pause {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane routines` lists it.
        timer: String,
    },
    /// Resume a paused routine at its next occurrence.
    Resume {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane routines` lists it.
        timer: String,
    },
    /// Cancel a routine or follow-up for good.
    Cancel {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane routines` lists it.
        timer: String,
    },
    /// Make a routine of yours a read-only watch of one pull request: when
    /// its head, checks and reviews are as the last handled run saw them,
    /// the run is logged as checked with no change and no model is started.
    #[command(name = "watch-pr", group(ArgGroup::new("watch").required(true)))]
    WatchPr {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane routines` lists it.
        timer: String,
        /// The pull request, as owner/name#number.
        #[arg(group = "watch", value_name = "OWNER/NAME#NUMBER")]
        pull_request: Option<PrWatch>,
        /// Stop watching: wake on every occurrence again.
        #[arg(long, group = "watch")]
        off: bool,
    },
    /// Name the cheap model that triages a routine of yours before each
    /// occurrence wakes the lead: it can only keep the lead asleep, with its
    /// reason in the run history, or wake it. Errors and unclear answers
    /// wake the lead.
    #[command(group(ArgGroup::new("model_or_inherit").required(true)))]
    Triage {
        /// The space (paired hub name); may be left out if only one is paired.
        #[arg(short, long)]
        space: Option<String>,
        /// Its number, as `threadlane routines` lists it.
        timer: String,
        /// The model, as the hub machine's backend names it.
        #[arg(group = "model_or_inherit")]
        model: Option<String>,
        /// The backend that runs the model (claude, codex, antigravity or
        /// opencode); left out, the hub machine's first free backend runs it.
        #[arg(long, requires = "model")]
        backend: Option<BackendKind>,
        /// Drop the routine's own model and follow the project's triage
        /// setting for routines again.
        #[arg(long, group = "model_or_inherit")]
        inherit: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // The service runs many tasks; everything else is one request at a time.
    let service = matches!(
        cli.command,
        Command::Hub {
            command: HubCommand::Run | HubCommand::Legacy { .. }
        }
    );
    let runtime = if service {
        tokio::runtime::Builder::new_multi_thread()
    } else {
        tokio::runtime::Builder::new_current_thread()
    }
    .enable_all()
    .build();
    let runtime = match runtime {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("threadlane: cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(cli.command)) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("threadlane: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Tells once that an old command has a new name; it still works.
fn moved(old: &str, new: &str) {
    eprintln!("threadlane: `threadlane {old}` is now `threadlane {new}`");
}

/// This computer's service home.
fn home() -> anyhow::Result<Home> {
    Home::from_env()
}

/// The spaces of this computer's service, by name and socket, so the CLI
/// reaches them with no pairing. A registry that can't be read is skipped
/// with a warning: paired spaces still work.
fn local_spaces() -> Vec<(String, PathBuf)> {
    let Ok(home) = home() else {
        return Vec::new();
    };
    match Registry::load(&home) {
        Ok(registry) => registry
            .spaces
            .iter()
            .map(|space| (space.name.clone(), home.space_dir(space).socket()))
            .collect(),
        Err(error) => {
            eprintln!("threadlane: warning: {error:#}");
            Vec::new()
        }
    }
}

/// `threadlane hub …` on this computer. Gives back an old pairing command,
/// which needs the client.
async fn machine_hub(command: HubCommand) -> anyhow::Result<Result<ExitCode, HubCommand>> {
    match command {
        HubCommand::Legacy { args } => cli::run_legacy(args).await?,
        HubCommand::Run => cli::run_service(&home()?).await?,
        HubCommand::Start => {
            let home = home()?;
            let program = std::env::current_exe().context("finding this program")?;
            match cli::start_service(&home, &program, &["hub", "run"])? {
                cli::Started::AlreadyRunning(pid) => {
                    println!("Threadlane is already running here ({pid}).");
                }
                cli::Started::Started(pid) => {
                    println!("Threadlane is running here ({pid}).");
                    if Registry::load(&home)?.spaces.is_empty() {
                        println!("Make a space with: threadlane space new work");
                    }
                }
            }
        }
        HubCommand::Stop => match cli::stop_service(&home()?)? {
            Some(pid) => println!("Stopped Threadlane ({pid})."),
            None => println!("Threadlane isn't running here."),
        },
        HubCommand::Status => return Ok(Ok(hub_status(&home()?)?)),
        HubCommand::Check { space } => {
            for name in cli::check_spaces(&home()?, space.as_deref()).await? {
                println!("{name}: ok");
            }
        }
        HubCommand::Install => {
            let program = std::env::current_exe().context("finding this program")?;
            let user_home = std::env::var_os("HOME").context("HOME is not set")?;
            let unit = cli::install_service(&home()?, &program, Path::new(&user_home))?;
            println!(
                "Threadlane now runs in the background and after every restart ({}).",
                unit.display()
            );
        }
        HubCommand::Uninstall => {
            let user_home = std::env::var_os("HOME").context("HOME is not set")?;
            match cli::uninstall_service(Path::new(&user_home))? {
                Some(unit) => println!("Removed {}; Threadlane has stopped.", unit.display()),
                None => println!("Threadlane wasn't installed to run in the background."),
            }
        }
        alias => return Ok(Err(alias)),
    }
    Ok(Ok(ExitCode::SUCCESS))
}

/// The first characters of a membership's id, enough to name it.
fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

fn hub_status(home: &Home) -> anyhow::Result<ExitCode> {
    let running = running_service(home)?;
    match running {
        Some(pid) => println!(
            "Threadlane is running here ({pid}), from {}.",
            home.root().display()
        ),
        None => println!("Threadlane isn't running here ({}).", home.root().display()),
    }
    let registry = Registry::load(home)?;
    if registry.spaces.is_empty() && registry.memberships.is_empty() {
        println!("No spaces yet. Make one with: threadlane space new work");
    }
    for space in &registry.spaces {
        let dir = home.space_dir(space);
        let state = if threadlane_hub::service::space_in_use(&dir) {
            "running"
        } else {
            "stopped"
        };
        println!("{}  {state}  {}", space.name, dir.root().display());
    }
    for membership in &registry.memberships {
        let dir = home.membership_dir(membership);
        let hub = threadlane_hub::remote_runner::enrolled_hub(&dir)
            .unwrap_or_else(|| "a primary".to_owned());
        println!(
            "worker {}  for {hub}  {}",
            short_id(&membership.id),
            dir.root().display()
        );
    }
    Ok(if running.is_some() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

async fn run(command: Command) -> anyhow::Result<ExitCode> {
    // Local discovery finds hubs whose address changed; THREADLANE_LOCAL_DISCOVERY=off turns it off.
    let local_discovery = std::env::var("THREADLANE_LOCAL_DISCOVERY").map_or(true, |value| {
        !matches!(value.as_str(), "off" | "0" | "false")
    });
    let command = match command {
        Command::Hub { command } => match machine_hub(command).await? {
            Ok(code) => return Ok(code),
            Err(alias) => Command::Hub { command: alias },
        },
        command => command,
    };
    let mut core = ClientCore::load(ClientDirs::from_env()?)?
        .with_local_discovery(local_discovery)
        .with_local_spaces(local_spaces());
    match command {
        Command::Hub { command } => hub(&mut core, command).await?,
        Command::Space { command } => return space(&mut core, command).await,
        Command::Worker { command } => worker(&core, command).await?,
        Command::PairCode { space } => {
            moved("pair-code", "space invite");
            let issued = core.pair_code(space.as_deref()).await?;
            let minutes = issued
                .expires_at
                .saturating_since(SystemClock.now())
                .as_secs()
                .div_ceil(60);
            println!(
                "[{}] join code, for one use within {minutes} minutes:\n{}",
                issued.space, issued.code
            );
        }
        Command::Clients { space } => {
            moved("clients", "space clients");
            for client in core.clients(space.as_deref()).await? {
                let revoked = if client.is_active() { "" } else { " (revoked)" };
                println!("{} ({}){revoked}", client.name, client.role);
            }
        }
        Command::Revoke { space, name } => {
            moved("revoke", "space revoke");
            let client = core.revoke(space.as_deref(), &name).await?;
            println!("revoked {}", client.name);
        }
        Command::Status => return Ok(status(&core).await),
        Command::Projects { space, archived } => {
            let listed = core.project_list(space.as_deref(), archived).await?;
            for project in listed
                .projects
                .into_iter()
                .filter(|project| project.archived == archived)
            {
                let mut flags = Vec::new();
                if project.is_general {
                    flags.push("general");
                }
                if project.paused {
                    flags.push("paused");
                }
                if project.archived {
                    flags.push("archived");
                }
                if flags.is_empty() {
                    println!("[{}] {}", listed.space, project.name);
                } else {
                    println!("[{}] {} ({})", listed.space, project.name, flags.join(", "));
                }
            }
        }
        Command::Project {
            command:
                ProjectCommand::Add {
                    space,
                    name,
                    description,
                },
        } => {
            let project = core
                .create_project(space.as_deref(), &name, &description)
                .await?;
            println!("created project {}", project.name);
        }
        Command::Project {
            command: ProjectCommand::Pause { space, name },
        } => {
            let project = core.set_paused(space.as_deref(), Some(&name), true).await?;
            println!("paused project {}", project.name);
        }
        Command::Project {
            command: ProjectCommand::Resume { space, name },
        } => {
            let project = core
                .set_paused(space.as_deref(), Some(&name), false)
                .await?;
            println!("resumed project {}", project.name);
        }
        Command::Project {
            command: ProjectCommand::Archive { space, name },
        } => {
            let project = core.set_archived(space.as_deref(), &name, true).await?;
            println!("archived project {}", project.name);
        }
        Command::Project {
            command: ProjectCommand::Unarchive { space, name },
        } => {
            let project = core.set_archived(space.as_deref(), &name, false).await?;
            println!("unarchived project {}", project.name);
        }
        Command::Project {
            command: ProjectCommand::Delete { space, name, yes },
        } => {
            let preview = core.delete_preview(space.as_deref(), &name).await?;
            println!(
                "Deleting {name:?} permanently removes {} from Threadlane.",
                preview.inventory()
            );
            println!("Branches and pull requests on GitHub are not touched.");
            let confirmed = confirm_deletion(
                "project",
                &name,
                yes,
                io::stdin().lock(),
                io::stdout().lock(),
            )?;
            let (deleted, leftovers) = core
                .delete_project(space.as_deref(), &name, &confirmed)
                .await?;
            println!("Deleted {name:?} and {}.", deleted.inventory());
            for path in leftovers {
                eprintln!("Workspace cleanup still needed for {path}");
            }
        }
        Command::Task {
            command: TaskCommand::Cancel { space, task },
        } => {
            let task = core.cancel_task(space.as_deref(), &task).await?;
            println!("{} is {}", task.id, task.status);
        }
        Command::Task {
            command: TaskCommand::Retry { space, task },
        } => {
            let task = core.retry_task(space.as_deref(), &task).await?;
            println!("{} is {}", task.id, task.status);
        }
        Command::Task {
            command: TaskCommand::Archive { space, task },
        } => {
            let task = core
                .set_task_archived(space.as_deref(), &task, true)
                .await?;
            println!("{} is archived", task.id);
        }
        Command::Task {
            command: TaskCommand::Unarchive { space, task },
        } => {
            let task = core
                .set_task_archived(space.as_deref(), &task, false)
                .await?;
            println!("{} is back on the board", task.id);
        }
        Command::Repo {
            command:
                RepoCommand::Add {
                    space,
                    project,
                    branch,
                    name,
                    remote,
                },
        } => {
            let repository = core
                .add_repository(
                    space.as_deref(),
                    project.as_deref(),
                    &name,
                    &remote,
                    branch.as_deref(),
                )
                .await?;
            println!(
                "registered repository {} ({}, branch {})",
                repository.name, repository.remote_url, repository.default_branch
            );
        }
        Command::Repo {
            command:
                RepoCommand::SetBranch {
                    space,
                    project,
                    name,
                    branch,
                },
        } => {
            let repository = core
                .set_repository_branch(space.as_deref(), project.as_deref(), &name, &branch)
                .await?;
            println!(
                "repository {} now starts new tasks from {}",
                repository.name, repository.default_branch
            );
        }
        Command::Repos { space, project } => {
            for repository in core
                .repositories(space.as_deref(), project.as_deref())
                .await?
            {
                println!(
                    "{} {} ({})",
                    repository.name, repository.remote_url, repository.default_branch
                );
            }
        }
        Command::Agent {
            command: AgentCommand::Skills { space },
        } => {
            let (skills, unavailable) = core.installed_skills(space.as_deref()).await?;
            for skill in skills {
                println!("{}={}", skill.backend, skill.name);
            }
            for backend in unavailable {
                eprintln!("{backend}: could not list skills");
            }
        }
        Command::Agents { space } => {
            for agent in core.agents(space.as_deref()).await? {
                println!("{} ({})", agent.name, agent.role);
                for skill in agent.skills {
                    println!("  {}={}", skill.backend, skill.name);
                }
            }
        }
        Command::Agent {
            command:
                AgentCommand::Add {
                    space,
                    name,
                    named,
                    template,
                    role,
                    instructions,
                    mut backends,
                    skills,
                    playbooks,
                    models,
                },
        } => {
            let mut name = named.or(name);
            let (mut role, mut instructions) = (role, instructions);
            if let Some(id) = template {
                let templates = core.agent_templates(space.as_deref()).await?;
                let Some(template) = templates.into_iter().find(|template| template.id == id)
                else {
                    anyhow::bail!("no template {id:?}; see `threadlane agent templates`");
                };
                name.get_or_insert(template.name);
                role.get_or_insert(template.id);
                instructions.get_or_insert(template.instructions);
                if backends.is_empty() {
                    backends = template.backends;
                }
            }
            let agent = core
                .create_agent_profile_with_playbooks(
                    space.as_deref(),
                    &name.unwrap_or_default(),
                    &role.unwrap_or_default(),
                    &instructions.unwrap_or_default(),
                    &backends,
                    models.into_iter().collect(),
                    skills,
                    playbooks,
                )
                .await?;
            println!("created agent {} ({})", agent.name, agent.role);
        }
        Command::Agent {
            command:
                AgentCommand::Edit {
                    space,
                    agent,
                    name,
                    role,
                    instructions,
                    instructions_file,
                    skills,
                    clear_skills,
                    playbooks,
                    clear_playbooks,
                    backends,
                    models,
                },
        } => {
            let instructions = match instructions_file {
                Some(path) => Some(
                    std::fs::read_to_string(&path)
                        .with_context(|| format!("reading {}", path.display()))?,
                ),
                None => instructions,
            };
            let request = OrgRequest::UpdateAgent {
                skills: (clear_skills || !skills.is_empty()).then_some(skills),
                playbooks: (clear_playbooks || !playbooks.is_empty()).then_some(playbooks),
                agent,
                name,
                role,
                instructions,
                backends,
                models: (!models.is_empty()).then(|| models.into_iter().collect()),
            };
            let agent = core.update_agent(space.as_deref(), request).await?;
            println!("updated agent {} ({})", agent.name, agent.role);
        }
        Command::Agent {
            command: AgentCommand::Delete { space, name, yes },
        } => {
            let confirmed =
                confirm_deletion("agent", &name, yes, io::stdin().lock(), io::stdout().lock())?;
            let deleted = core
                .delete_agent(space.as_deref(), &name, &confirmed)
                .await?;
            println!("deleted agent {deleted}");
        }
        Command::Agent {
            command: AgentCommand::Templates { space },
        } => {
            for template in core.agent_templates(space.as_deref()).await? {
                println!("{}: {}, {}", template.id, template.name, template.role);
            }
        }
        Command::Bindings { space, project } => {
            for binding in core.bindings(space.as_deref(), project.as_deref()).await? {
                let lead = if binding.is_lead { ", lead" } else { "" };
                println!(
                    "{} ({}{lead}): {}",
                    binding.agent,
                    binding.role,
                    binding.mode.map_or("follows the project", Mode::as_str)
                );
            }
        }
        Command::Mode {
            space,
            project,
            agent,
            mode,
        } => {
            let binding = core
                .set_mode(space.as_deref(), project.as_deref(), &agent, mode)
                .await?;
            match binding.mode {
                Some(mode) => println!("{} is now {mode}", binding.agent),
                None => println!("{} now follows the project", binding.agent),
            }
        }
        Command::Send {
            space,
            project,
            task,
            no_wait,
            timeout,
            text,
        } => {
            let space = space.as_deref();
            if !no_wait {
                // Show what was already waiting first, so an older message is
                // not mistaken for the reply.
                for item in core.poll_feed(space, Duration::ZERO).await? {
                    print_item(&item);
                }
                core.commit_feed()?;
            }
            let sent = match &task {
                Some(task) => core.send_to_task(space, task, &text.join(" ")).await?,
                None => {
                    core.send(space, project.as_deref(), &text.join(" "))
                        .await?
                }
            };
            let label = match (&task, &sent.project) {
                (Some(task), _) => format!("{}/{task}", sent.space),
                (None, Some(project)) => format!("{}/{project}", sent.space),
                (None, None) => sent.space.clone(),
            };
            let duplicate = if sent.accepted.duplicate {
                " (already accepted before)"
            } else {
                ""
            };
            println!(
                "[{label}] accepted as event {}{duplicate}",
                sent.accepted.event_id
            );
            if !no_wait {
                core.wait_for_message(space, Duration::from_secs(timeout), print_item)
                    .await?;
            }
        }
        Command::Decisions {
            command: Some(DecisionsCommand::Stats { space, days }),
            ..
        } => {
            let rows = core.decision_stats(space.as_deref(), days).await?;
            if rows.is_empty() {
                println!("no decisions in the last {days} days");
                return Ok(ExitCode::SUCCESS);
            }
            let project = rows
                .iter()
                .map(|r| r.project.len())
                .max()
                .unwrap_or(0)
                .max(7);
            let tool = rows.iter().map(|r| r.tool.len()).max().unwrap_or(0).max(4);
            println!(
                "{:project$}  {:tool$}  {:10}  {:>5}  {:>8}  {:>9}",
                "PROJECT", "TOOL", "BY", "COUNT", "DECLINED", "WAIT"
            );
            let (mut count, mut declined) = (0, 0);
            for row in &rows {
                count += row.count;
                declined += row.declined;
                let wait = row
                    .median_wait_secs
                    .map_or_else(|| "-".to_owned(), |secs| format!("{secs}s"));
                let hint = if row.answered_by == AnsweredBy::You
                    && row.declined == 0
                    && row.count - row.questions >= 10
                {
                    "  always approved: consider a rule"
                } else {
                    ""
                };
                println!(
                    "{:project$}  {:tool$}  {:10}  {:>5}  {:>8}  {wait:>9}{hint}",
                    row.project,
                    row.tool,
                    row.answered_by.as_str(),
                    row.count,
                    row.declined
                );
            }
            println!(
                "{:project$}  {:tool$}  {:10}  {count:>5}  {declined:>8}",
                "total", "", ""
            );
        }
        Command::Decisions {
            space,
            command: None,
        } => return decisions(&core, space.as_deref()).await,
        Command::Answer {
            space,
            note,
            always,
            decision,
            option,
        } => {
            let answered = if always {
                core.answer_always(space.as_deref(), &decision, &option, note.as_deref())
                    .await?
            } else {
                core.answer(space.as_deref(), &decision, &option, note.as_deref())
                    .await?
            };
            let chosen = answered
                .decision
                .chosen()
                .map_or("?", |option| option.label.as_str());
            if answered.recorded {
                println!(
                    "[{}] {} answered: {chosen}",
                    answered.space, answered.decision.id
                );
            } else {
                println!(
                    "[{}] {} was already answered ({chosen}); this answer was ignored",
                    answered.space, answered.decision.id
                );
            }
        }
        Command::Feed {
            space,
            follow,
            from_start,
            peek,
        } => {
            let space = space.as_deref();
            if from_start {
                core.rewind_feed(space)?;
            }
            if follow {
                // Pushed by the hub over iroh, long-polled over a socket.
                let mut feed = core.follow(space)?;
                let mut interrupted = std::pin::pin!(tokio::signal::ctrl_c());
                loop {
                    let item = tokio::select! {
                        item = feed.recv() => item,
                        _ = &mut interrupted => break,
                    };
                    let Some(item) = item else { break };
                    let item = item?;
                    print_item(&item);
                    if !peek {
                        core.acknowledge(&item)?;
                    }
                }
            } else {
                for item in core.poll_feed(space, Duration::ZERO).await? {
                    print_item(&item);
                }
            }
            if !peek {
                core.commit_feed()?;
            }
        }
        Command::Routines { space, project } => {
            let timers = core.routines(space.as_deref(), project.as_deref()).await?;
            if timers.is_empty() {
                println!("no routines or follow-ups");
            }
            for timer in timers {
                println!("{}", timer_line(&timer));
            }
        }
        Command::Routine { command } => routine(&core, command).await?,
        Command::Ceiling {
            space,
            project,
            space_wide,
            mode,
        } => {
            let ceiling = if space_wide {
                core.set_space_ceiling(space.as_deref(), mode).await?
            } else {
                core.set_ceiling(space.as_deref(), project.as_deref(), mode)
                    .await?
            };
            println!("the ceiling is now {ceiling}");
        }
        Command::Rules { space, project } => {
            let rules = core
                .standing_rules(space.as_deref(), project.as_deref())
                .await?;
            if rules.is_empty() {
                println!("no standing rules");
            }
            for listed in rules {
                let rule = &listed.rule;
                let revoked = if rule.revoked_at.is_some() {
                    " (revoked)"
                } else {
                    ""
                };
                println!(
                    "{} {}/{}: {} {}, used {} times{revoked}",
                    rule.id, listed.project, listed.agent, rule.tool, rule.pattern, rule.uses
                );
            }
        }
        Command::Rule {
            command: RuleCommand::Revoke { space, rule },
        } => {
            let revoked = core.revoke_rule(space.as_deref(), &rule).await?;
            println!("revoked rule {}", revoked.rule.id);
        }
        Command::AtOnce {
            space,
            machine,
            slots,
        } => {
            core.set_machine_slots(space.as_deref(), machine.into(), slots)
                .await?;
            println!("Machine {machine} has {slots} run slots");
        }
        Command::PauseWorker { space, machine } => {
            moved("pause-worker", "worker pause");
            use threadlane_core::model::WorkerPause;
            let pause = core
                .set_worker_paused(space.as_deref(), machine.into(), true)
                .await?;
            println!(
                "Machine {machine} is {}",
                match pause {
                    Some(WorkerPause::Draining) => "draining: its current run finishes first",
                    _ => "paused",
                }
            );
        }
        Command::ResumeWorker { space, machine } => {
            moved("resume-worker", "worker resume");
            core.set_worker_paused(space.as_deref(), machine.into(), false)
                .await?;
            println!("Machine {machine} takes new tasks again");
        }
        Command::Pacing {
            space,
            rate,
            quiet,
            zone,
            digest,
            off,
        } => {
            use threadlane_core::model::{Pacing, QuietHours};
            let quiet = quiet
                .zip(zone)
                .map(|(range, zone)| {
                    let (start, end) = range
                        .split_once('-')
                        .ok_or_else(|| anyhow::anyhow!("quiet hours must be HH:MM-HH:MM"))?;
                    Ok::<_, anyhow::Error>(QuietHours {
                        start_minute: quiet_minute(start)?,
                        end_minute: quiet_minute(end)?,
                        time_zone: zone,
                    })
                })
                .transpose()?;
            let space = space.as_deref();
            let mut pacing = if off {
                Pacing::default()
            } else {
                core.pacing(space).await?
            };
            if off || rate.is_some() || quiet.is_some() || digest.is_some() {
                pacing.rate = rate.or(pacing.rate);
                pacing.quiet = quiet.or(pacing.quiet);
                pacing.digest_minutes = digest.or(pacing.digest_minutes);
                pacing = core.set_pacing(space, pacing).await?;
            }
            println!(
                "Rate: {}",
                pacing
                    .rate
                    .map_or_else(|| "off".to_owned(), |rate| format!("{rate}/hour"))
            );
            println!(
                "Quiet hours: {}",
                pacing.quiet.map_or_else(
                    || "off".to_owned(),
                    |quiet| {
                        format!(
                            "{}-{} ({})",
                            local_time(quiet.start_minute),
                            local_time(quiet.end_minute),
                            quiet.time_zone
                        )
                    }
                )
            );
            println!(
                "Digest: {}",
                pacing
                    .digest_minutes
                    .map_or_else(|| "off".to_owned(), |minutes| format!("{minutes} minutes"))
            );
        }
        Command::Stop(args) => {
            core.stop(args.space.as_deref(), args.target()?).await?;
            println!("Stop requested.");
        }
        Command::Resume(args) => {
            core.resume_lane(args.space.as_deref(), args.target()?)
                .await?;
            println!("Lane resumed.");
        }
        Command::Operations(command) => {
            let (space, request) = operations_request(command);
            let reply = core.operations(space.as_deref(), request).await?;
            println!("{}", serde_json::to_string_pretty(&reply)?);
        }
        Command::Dreaming {
            cadence,
            space,
            project,
        } => {
            let request = dreaming_request(&cadence, project, local_zone)?;
            let reply = core.memory(space.as_deref(), request).await?;
            println!("{}", serde_json::to_string_pretty(&reply)?);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn quiet_minute(value: &str) -> anyhow::Result<u16> {
    let [h1, h2, b':', m1, m2] = value.as_bytes() else {
        anyhow::bail!("{value:?} must be a time in HH:MM");
    };
    anyhow::ensure!(
        [h1, h2, m1, m2].into_iter().all(u8::is_ascii_digit),
        "{value:?} must be a time in HH:MM"
    );
    let (hour, minute) = parse_time(value).map_err(anyhow::Error::msg)?;
    Ok(u16::from(hour) * 60 + u16::from(minute))
}

fn local_time(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

async fn routine(core: &ClientCore, command: RoutineCommand) -> anyhow::Result<()> {
    match command {
        RoutineCommand::Add {
            space,
            project,
            every,
            daily,
            weekdays,
            at,
            zone,
            skip_after_minutes,
            instruction,
        } => {
            let rule = match (every, daily, at) {
                (Some(minutes), _, _) => Rule::Interval { minutes },
                (_, Some((hour, minute)), _) => Rule::Daily { hour, minute },
                (_, _, Some((hour, minute))) => Rule::Weekdays {
                    days: weekdays,
                    hour,
                    minute,
                },
                _ => anyhow::bail!("give --every, --daily, or --weekdays with --at"),
            };
            let zone = match zone {
                Some(zone) => zone,
                None => local_zone().ok_or_else(|| {
                    anyhow::anyhow!("this computer's time zone is unknown; give --zone")
                })?,
            };
            let timer = core
                .add_routine_with_grace(
                    space.as_deref(),
                    project.as_deref(),
                    &instruction.join(" "),
                    Recurrence { rule, zone },
                    skip_after_minutes,
                )
                .await?;
            println!("created routine {}", timer_line(&timer));
        }
        RoutineCommand::Pause { space, timer } => {
            let timer = core.pause_timer(space.as_deref(), &timer).await?;
            println!("paused {}", timer_line(&timer));
        }
        RoutineCommand::Resume { space, timer } => {
            let timer = core.resume_timer(space.as_deref(), &timer).await?;
            println!("resumed {}", timer_line(&timer));
        }
        RoutineCommand::Cancel { space, timer } => {
            let timer = core.cancel_timer(space.as_deref(), &timer).await?;
            println!("cancelled {}", timer.id);
        }
        RoutineCommand::WatchPr {
            space,
            timer,
            pull_request,
            off: _,
        } => {
            let timer = core
                .watch_pull_request(space.as_deref(), &timer, pull_request)
                .await?;
            println!("{}", timer_line(&timer));
        }
        RoutineCommand::Triage {
            space,
            timer,
            model,
            backend,
            inherit: _,
        } => {
            let timer = core
                .set_routine_triage_model(space.as_deref(), &timer, model, backend)
                .await?;
            println!("{}", timer_line(&timer));
        }
    }
    Ok(())
}

/// A timer on one line: its number, cadence, when next, and instruction.
fn timer_line(timer: &Timer) -> String {
    let what = timer
        .recurrence
        .as_ref()
        .map_or_else(|| "follow-up".to_owned(), ToString::to_string);
    let wait = timer.due_at.saturating_since(SystemClock.now()).as_secs() / 60;
    let next = match (wait / (24 * 60), wait / 60 % 24, wait % 60) {
        (0, 0, 0) => "due now".to_owned(),
        (0, 0, minutes) => format!("next in {minutes}m"),
        (0, hours, minutes) => format!("next in {hours}h {minutes}m"),
        (days, hours, _) => format!("next in {days}d {hours}h"),
    };
    let paused = if timer.status == TimerStatus::Paused {
        " (paused)"
    } else {
        ""
    };
    let by = match timer.created_by {
        TimerCreator::User => String::new(),
        other => format!(", set by {other}"),
    };
    let policy = timer
        .missed_grace_minutes
        .map_or_else(String::new, |n| format!(", skip if more than {n}m late"));
    let watch = timer.watch_pr.as_ref().map_or_else(String::new, |pull| {
        format!(", watching {pull}: skips when unchanged")
    });
    let triage = timer
        .triage_model
        .as_ref()
        .map_or_else(String::new, |model| match timer.triage_backend {
            Some(backend) => format!(", triaged by {model} on {backend}"),
            None => format!(", triaged by {model}"),
        });
    format!(
        "{} {what}, {next}{paused}{by}{policy}{watch}{triage}: {}",
        timer.id, timer.instruction
    )
}

/// An agent's own mode, or `None` to follow the project. An alias so clap
/// takes the value as required rather than the argument as optional.
type OwnMode = Option<Mode>;

/// A mode, or `follow` for the project's.
fn own_mode(text: &str) -> Result<OwnMode, String> {
    match text {
        "follow" | "project" => Ok(None),
        mode => mode.parse().map(Some).map_err(|_| {
            format!("{text:?} is not off, on_request, assisted, autonomous, or follow")
        }),
    }
}

/// `HH:MM`, a local time of day.
fn parse_time(text: &str) -> Result<(u8, u8), String> {
    let parsed = text.split_once(':').and_then(|(hour, minute)| {
        let hour: u8 = hour.parse().ok()?;
        let minute: u8 = minute.parse().ok()?;
        (hour < 24 && minute < 60).then_some((hour, minute))
    });
    parsed.ok_or_else(|| format!("{text:?} is not a time like 08:30"))
}

/// An interval in minutes: `90`, `90m`, or `2h`.
fn parse_every(text: &str) -> Result<u32, String> {
    let text = text.trim();
    let (number, unit) = match text.strip_suffix('h') {
        Some(hours) => (hours, 60),
        None => (text.strip_suffix('m').unwrap_or(text), 1),
    };
    number
        .parse::<u32>()
        .ok()
        .and_then(|number| number.checked_mul(unit))
        .filter(|minutes| *minutes > 0)
        .ok_or_else(|| format!("{text:?} is not an interval like 90m or 2h"))
}

/// This computer's time zone name: `TZ`, else where `/etc/localtime` points.
fn local_zone() -> Option<String> {
    if let Ok(zone) = std::env::var("TZ")
        && !zone.trim().is_empty()
    {
        return Some(zone.trim().trim_start_matches(':').to_owned());
    }
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let target = target.to_str()?;
    let (_, zone) = target.split_once("zoneinfo/")?;
    Some(zone.to_owned())
}

async fn hub(core: &mut ClientCore, command: HubCommand) -> anyhow::Result<()> {
    match command {
        HubCommand::Add { name, path } => {
            moved("hub add", "space adopt (to host it here)");
            core.pair(&name, path)?;
            if let Some(hub) = core.hubs().iter().find(|hub| hub.name == name) {
                println!("paired {}: {}", hub.name, hub.reach);
            }
        }
        HubCommand::Join { name, code } => {
            moved("hub join NAME CODE", "space join CODE --name NAME");
            core.join(&name, &code).await?;
            if let Some(hub) = core.hubs().iter().find(|hub| hub.name == name) {
                println!("paired {}: {}", hub.name, hub.reach);
            }
        }
        HubCommand::List => {
            moved("hub list", "space list");
            if core.hubs().is_empty() {
                println!("no hubs paired");
            }
            for hub in core.hubs() {
                println!("{}  {}", hub.name, hub.reach);
            }
        }
        HubCommand::Remove { name } => {
            moved("hub remove", "space forget");
            core.unpair(&name)?;
            println!("removed {name}");
        }
        HubCommand::Start
        | HubCommand::Run
        | HubCommand::Stop
        | HubCommand::Status
        | HubCommand::Check { .. }
        | HubCommand::Install
        | HubCommand::Uninstall
        | HubCommand::Legacy { .. } => unreachable!("run by machine_hub"),
    }
    Ok(())
}

async fn space(core: &mut ClientCore, command: SpaceCommand) -> anyhow::Result<ExitCode> {
    match command {
        SpaceCommand::New { name } => {
            let home = home()?;
            let space = new_space(&home, &name)?;
            let dir = home.space_dir(&space);
            if running_service(&home)?.is_some() {
                println!(
                    "Made the space {name}; Threadlane starts it now ({}).",
                    dir.root().display()
                );
            } else {
                println!(
                    "Made the space {name} ({}). Start it with: threadlane hub start",
                    dir.root().display()
                );
            }
        }
        SpaceCommand::List => {
            if core.hubs().is_empty() {
                println!("no spaces yet; make one with: threadlane space new work");
            }
            for hub in core.hubs() {
                if core.is_local_space(&hub.name) {
                    println!("{}  on this computer", hub.name);
                } else {
                    println!("{}  {}", hub.name, hub.reach);
                }
            }
        }
        SpaceCommand::Adopt { dir, name } => {
            let home = home()?;
            let adopted = adopt_space(&home, &dir, name.as_deref())?;
            println!(
                "{} is now the space {} on this computer.",
                adopted.space.path.display(),
                adopted.space.name
            );
            for table in adopted.overridden {
                println!(
                    "Its [{table}] settings differ from {}, so it now uses this computer's.",
                    home.machine_config().display()
                );
            }
            if running_service(&home)?.is_none() {
                println!("Start it with: threadlane hub start");
            }
        }
        SpaceCommand::Invite { space } => {
            let spaces = if space.is_empty() {
                vec![None]
            } else {
                space.into_iter().map(Some).collect()
            };
            let mut names = Vec::new();
            let mut codes = Vec::new();
            let mut expires_at = None;
            for space in spaces {
                let issued = core.pair_code(space.as_deref()).await?;
                names.push(issued.space);
                codes.push(issued.code);
                expires_at = expires_at
                    .min(Some(issued.expires_at))
                    .or(Some(issued.expires_at));
            }
            let code =
                threadlane_transport_iroh::bundle_codes(&codes).map_err(anyhow::Error::msg)?;
            let minutes = expires_at
                .map_or(0, |expires| {
                    expires.saturating_since(SystemClock.now()).as_secs()
                })
                .div_ceil(60);
            println!(
                "[{}] join code, for one use within {minutes} minutes. On the other computer run:\nthreadlane space join {code}",
                names.join(", ")
            );
        }
        SpaceCommand::Join { code, name } => {
            let codes = threadlane_transport_iroh::unbundle_codes(&code);
            anyhow::ensure!(
                codes.len() == 1 || name.is_none(),
                "this code joins {} spaces, each under its own name; leave out --name",
                codes.len()
            );
            for code in codes {
                let name = join_space(core, &code, name.clone()).await?;
                if let Some(hub) = core.hubs().iter().find(|hub| hub.name == name) {
                    println!("joined {}: {}", hub.name, hub.reach);
                }
            }
        }
        SpaceCommand::Forget { space } => {
            if core.is_local_space(&space) {
                anyhow::bail!(
                    "{space} is a space of this computer; delete it with `threadlane space delete {space}`"
                );
            }
            core.unpair(&space)?;
            println!("forgot {space}");
        }
        SpaceCommand::Delete { space } => {
            let home = home()?;
            anyhow::ensure!(
                Registry::load(&home)?.find(&space).is_some(),
                "{space} isn't a space of this computer; to stop using a space from elsewhere, run `threadlane space forget {space}`"
            );
            print!("This deletes {space} with all its tasks and history. Type its name to go on: ");
            io::stdout().flush()?;
            let mut typed = String::new();
            io::stdin().lock().read_line(&mut typed)?;
            if typed.trim() != space {
                println!("Kept {space}.");
                return Ok(ExitCode::FAILURE);
            }
            let removed = remove_space(&home, &space)?;
            if let Some(dir) = removed.deleted {
                println!("Deleted {space} ({}).", dir.display());
            }
            if let Some(dir) = removed.kept {
                println!(
                    "Removed {space} from this computer; its folder stays at {} because it was adopted.",
                    dir.display()
                );
            }
        }
        SpaceCommand::Export { space, to } => {
            let home = home()?;
            let to = to.unwrap_or_else(|| PathBuf::from(format!("{space}.tlspace")));
            let exported = threadlane_hub::service::export_space(&home, &space, &to)?;
            println!(
                "Wrote {space} to {}. It holds the space's key, so only you can read it; delete it once it is imported.",
                exported.archive.display()
            );
            println!(
                "On the primary run: threadlane space import {}",
                exported.archive.display()
            );
            println!(
                "This computer no longer runs {space}; its folder stays at {}.",
                exported.folder.display()
            );
            if exported.worktrees {
                println!(
                    "Worktrees with unfinished work stay in that folder. Tasks that used them start over from their last checkpoint on the primary."
                );
            }
            println!(
                "To work for {space} from here, run `threadlane worker invite -s {space}` on the primary, then `threadlane worker join CODE` here."
            );
        }
        SpaceCommand::Import { file, name } => {
            let home = home()?;
            let space = threadlane_hub::service::import_space(&home, &file, name.as_deref())?;
            println!(
                "Imported {} into {}.",
                space.name,
                home.space_dir(&space).root().display()
            );
            if running_service(&home)?.is_none() {
                println!("Start it with: threadlane hub start");
            }
        }
        SpaceCommand::Clients { space } => {
            for client in core.clients(space.as_deref()).await? {
                let revoked = if client.is_active() { "" } else { " (revoked)" };
                println!("{} ({}){revoked}", client.name, client.role);
            }
        }
        SpaceCommand::Revoke { space, name } => {
            let client = core.revoke(space.as_deref(), &name).await?;
            println!("revoked {}", client.name);
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Joins with `code` under `name`, or under the space's own name when
/// none is given. Returns the name used.
async fn join_space(
    core: &mut ClientCore,
    code: &str,
    name: Option<String>,
) -> anyhow::Result<String> {
    if let Some(name) = name {
        core.join(&name, code).await?;
        return Ok(name);
    }
    let pending = format!(
        "joining-{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    );
    core.join(&pending, code).await?;
    let hub = core
        .hubs()
        .iter()
        .find(|hub| hub.name == pending)
        .cloned()
        .context("the new pairing is missing")?;
    let named = match core.status_for(&hub).await.info {
        Ok(info) => {
            let wanted = info.space.to_lowercase().replace(' ', "-");
            core.rename_pairing(&pending, &wanted)
                .map(|()| wanted)
                .map_err(anyhow::Error::from)
        }
        Err(error) => Err(anyhow::anyhow!(error)),
    };
    match named {
        Ok(name) => Ok(name),
        Err(error) => {
            eprintln!(
                "threadlane: joined, but kept the name {pending} ({error}); rename it with --name next time"
            );
            Ok(pending)
        }
    }
}

async fn worker(core: &ClientCore, command: WorkerCommand) -> anyhow::Result<()> {
    match command {
        WorkerCommand::Invite {
            space,
            project,
            guest,
        } => {
            anyhow::ensure!(
                project.is_none() || space.len() <= 1,
                "a project belongs to one space; name only that space"
            );
            let spaces = if space.is_empty() {
                vec![core.space_name(None)?]
            } else {
                space
            };
            let mut names = Vec::new();
            let mut codes = Vec::new();
            let mut expires_at = None;
            for space in spaces {
                let project = match &project {
                    Some(name) => {
                        let listed = core.projects(Some(&space)).await?;
                        let found = listed
                            .projects
                            .iter()
                            .find(|candidate| candidate.name.eq_ignore_ascii_case(name))
                            .with_context(|| format!("{space} has no project named {name:?}"))?;
                        Some(found.id)
                    }
                    None => None,
                };
                let issued = core.worker_code(&space, project, guest).await?;
                names.push(issued.space);
                codes.push(issued.code);
                expires_at = expires_at
                    .min(Some(issued.expires_at))
                    .or(Some(issued.expires_at));
            }
            let code =
                threadlane_transport_iroh::bundle_codes(&codes).map_err(anyhow::Error::msg)?;
            let minutes = expires_at
                .map_or(0, |expires| {
                    expires.saturating_since(SystemClock.now()).as_secs()
                })
                .div_ceil(60);
            println!(
                "[{}] worker code, for one use within {minutes} minutes. On the worker computer run:\nthreadlane worker join {code}",
                names.join(", ")
            );
        }
        WorkerCommand::Join { code } => {
            let home = home()?;
            for code in threadlane_transport_iroh::unbundle_codes(&code) {
                let membership = threadlane_hub::service::join_as_worker(&home, &code).await?;
                let hub =
                    threadlane_hub::remote_runner::enrolled_hub(&home.membership_dir(&membership))
                        .unwrap_or_else(|| "the primary".to_owned());
                println!("Joined {hub} as a worker ({}).", short_id(&membership.id));
            }
            if running_service(&home)?.is_none() {
                println!("Start Threadlane to take its tasks: threadlane hub start");
            }
        }
        WorkerCommand::Adopt { dir } => {
            let home = home()?;
            let membership = threadlane_hub::service::adopt_worker(&home, &dir)?;
            println!(
                "The service now runs the worker in {} ({}).",
                dir.display(),
                short_id(&membership.id)
            );
        }
        WorkerCommand::Leave { id } => {
            let home = home()?;
            let membership = threadlane_hub::service::leave_membership(&home, &id)?;
            println!(
                "Left {}; its files stay in {}.",
                short_id(&membership.id),
                home.membership_dir(&membership).root().display()
            );
        }
        WorkerCommand::List { space } => {
            let mut none = true;
            for listing in core.machines(space.as_deref()).await? {
                let machines = match listing.listed {
                    Ok(listed) => listed.machines,
                    Err(error) => {
                        println!("[{}] could not list workers: {error}", listing.space);
                        continue;
                    }
                };
                for machine in machines.iter().filter(|machine| !machine.is_hub) {
                    none = false;
                    let paused = if machine.pause.is_some() {
                        ", paused"
                    } else {
                        ""
                    };
                    println!(
                        "[{}] {} {}  {}, {}, {} slots{paused}",
                        listing.space,
                        machine.id,
                        machine.name,
                        machine.status,
                        machine.trust,
                        machine.max_parallel
                    );
                }
            }
            if none {
                println!("no workers");
            }
        }
        WorkerCommand::Pause { space, machine } => {
            use threadlane_core::model::WorkerPause;
            let pause = core
                .set_worker_paused(space.as_deref(), machine.into(), true)
                .await?;
            println!(
                "Machine {machine} is {}",
                match pause {
                    Some(WorkerPause::Draining) => "draining: its current run finishes first",
                    _ => "paused",
                }
            );
        }
        WorkerCommand::Resume { space, machine } => {
            core.set_worker_paused(space.as_deref(), machine.into(), false)
                .await?;
            println!("Machine {machine} takes new tasks again");
        }
        WorkerCommand::Remove { space, machine } => {
            let space = match space {
                Some(space) => space,
                None => core.space_name(None)?,
            };
            core.revoke_worker(&space, machine.into()).await?;
            println!("Removed machine {machine} from {space}");
        }
    }
    Ok(())
}

/// Prints each pending decision with its space; fails if a hub could not
/// list its decisions.
async fn decisions(core: &ClientCore, space: Option<&str>) -> anyhow::Result<ExitCode> {
    let mut code = ExitCode::SUCCESS;
    let mut none = true;
    for listed in core.decisions(space).await? {
        let decisions = match listed.decisions {
            Ok(decisions) => decisions,
            Err(error) => {
                code = ExitCode::FAILURE;
                println!("[{}] could not list decisions: {error}", listed.space);
                continue;
            }
        };
        for decision in decisions {
            none = false;
            let options: Vec<String> = decision
                .options
                .iter()
                .enumerate()
                .map(|(index, option)| {
                    if decision.recommended == u32::try_from(index).ok() {
                        format!("{} (recommended)", option.label)
                    } else {
                        option.label.clone()
                    }
                })
                .collect();
            println!("[{}] {} {}", listed.space, decision.id, decision.question);
            println!("    options: {}", options.join(", "));
        }
    }
    if none && code == ExitCode::SUCCESS {
        println!("nothing waits on you");
    }
    Ok(code)
}

/// Prints one line per hub; fails if any hub is not reachable.
async fn status(core: &ClientCore) -> ExitCode {
    let statuses = core.status().await;
    if statuses.is_empty() {
        println!("no hubs paired");
    }
    let mut all_reachable = true;
    for status in statuses {
        match status.info {
            Ok(info) => println!(
                "{}: reachable, space {}, ceiling {}",
                status.name, info.space, info.mode_ceiling
            ),
            Err(ApiError::Unreachable(reason)) => {
                all_reachable = false;
                println!("{}: unreachable ({reason})", status.name);
            }
            Err(error) => {
                all_reachable = false;
                println!("{}: error ({error})", status.name);
            }
        }
    }
    if all_reachable {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn print_item(item: &SpaceFeedItem) {
    match item.kind() {
        OutboxKind::Message => println!("[{}] {}", item.label(), item.text()),
        OutboxKind::Decision => println!("[{}] decision: {}", item.label(), item.text()),
        OutboxKind::SystemNotice => println!("[{}] notice: {}", item.space, item.text()),
    }
}

#[derive(Debug, Subcommand)]
enum OperationsCommand {
    /// Show operational metrics.
    Metrics {
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        /// Include only this project's records.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Inspect a project's lead lane or a task lane.
    Lane {
        /// Project name or task ID such as T-0001.
        target: String,
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Return a dead event to its lane once.
    Replay {
        /// Numeric event ID.
        #[arg(value_parser = clap::value_parser!(i64).range(1..))]
        event: i64,
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
    },
    /// Work with versioned memory.
    Memory {
        #[command(subcommand)]
        command: MemoryCommand,
    },
    /// Inspect the records carrying a trace ID.
    Trace {
        id: String,
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum MemoryCommand {
    /// Restore an earlier version as a new version by you.
    Rollback {
        path: String,
        #[arg(value_parser = clap::value_parser!(i64).range(1..))]
        version: i64,
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        /// The project, or General if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
    /// Find duplicate notes and stale references.
    Check {
        /// The space (paired hub name).
        #[arg(short, long)]
        space: Option<String>,
        /// The project, or General if left out.
        #[arg(short, long)]
        project: Option<String>,
    },
}

fn operations_request(command: OperationsCommand) -> (Option<String>, OperationsRequest) {
    use threadlane_core::client::LaneTarget;
    use threadlane_core::ids::{EventId, TaskId};

    match command {
        OperationsCommand::Metrics { space, project } => {
            (space, OperationsRequest::Metrics { project })
        }
        OperationsCommand::Lane { target, space } => {
            let task = target
                .get(..2)
                .filter(|prefix| prefix.eq_ignore_ascii_case("t-"))
                .and_then(|_| TaskId::parse(&target));
            let target = match task {
                Some(task) => LaneTarget::Task { task },
                None => LaneTarget::Lead {
                    project: Some(target),
                },
            };
            (space, OperationsRequest::Lane { target })
        }
        OperationsCommand::Replay { event, space } => (
            space,
            OperationsRequest::Replay {
                event: EventId(event),
            },
        ),
        OperationsCommand::Memory {
            command:
                MemoryCommand::Rollback {
                    path,
                    version,
                    space,
                    project,
                },
        } => (
            space,
            OperationsRequest::Rollback {
                project,
                path,
                version,
            },
        ),
        OperationsCommand::Trace { id, space } => (space, OperationsRequest::Trace { id }),
        OperationsCommand::Memory {
            command: MemoryCommand::Check { space, project },
        } => (space, OperationsRequest::CheckMemory { project }),
    }
}

#[cfg(test)]
mod operations_tests {
    use threadlane_core::client::LaneTarget;
    use threadlane_core::ids::{EventId, TaskId};

    use super::*;

    #[test]
    fn cli_parses_all_operations_without_opening_a_client() {
        use OperationsRequest::{Lane, Metrics, Replay, Rollback, Trace};
        for (args, expected_space, expected) in [
            (
                &["metrics", "-p", "Build", "-s", "work"][..],
                Some("work"),
                Metrics {
                    project: Some("Build".to_owned()),
                },
            ),
            (&["metrics"][..], None, Metrics { project: None }),
            (
                &["lane", "Build"][..],
                None,
                Lane {
                    target: LaneTarget::Lead {
                        project: Some("Build".to_owned()),
                    },
                },
            ),
            (
                &["lane", "t-0042"][..],
                None,
                Lane {
                    target: LaneTarget::Task { task: TaskId(42) },
                },
            ),
            (&["replay", "17"][..], None, Replay { event: EventId(17) }),
            (
                &[
                    "memory",
                    "rollback",
                    "project/notes/a.md",
                    "2",
                    "-p",
                    "Build",
                ][..],
                None,
                Rollback {
                    project: Some("Build".to_owned()),
                    path: "project/notes/a.md".to_owned(),
                    version: 2,
                },
            ),
            (
                &["trace", "event-17"][..],
                None,
                Trace {
                    id: "event-17".to_owned(),
                },
            ),
        ] {
            let parsed =
                Cli::try_parse_from(std::iter::once("threadlane").chain(args.iter().copied()))
                    .unwrap();
            let Command::Operations(command) = parsed.command else {
                panic!("expected operations command for {args:?}");
            };
            let (space, request) = operations_request(command);
            assert_eq!(space.as_deref(), expected_space, "{args:?}");
            assert_eq!(request, expected, "{args:?}");
        }
        assert!(Cli::try_parse_from(["threadlane", "replay", "0"]).is_err());
        assert!(Cli::try_parse_from(["threadlane", "memory", "rollback", "a", "0"]).is_err());
    }
}

fn dreaming_request(
    args: &[String],
    project: Option<String>,
    zone: impl FnOnce() -> Option<String>,
) -> anyhow::Result<threadlane_core::client::MemoryRequest> {
    use threadlane_core::client::MemoryRequest;

    let cadence = threadlane_client::parse_dreaming_cadence(
        &args.join(" "),
        &zone().unwrap_or_else(|| "UTC".to_owned()),
    )
    .map_err(anyhow::Error::msg)?;
    Ok(MemoryRequest::SetDreaming { project, cadence })
}

#[cfg(test)]
mod dreaming_cli_tests {
    use super::*;
    use threadlane_core::client::MemoryRequest;

    #[test]
    fn parses_dreaming_and_memory_check_without_contacting_a_hub() {
        for (words, expected) in [
            (&["off"][..], None),
            (
                &["daily", "07:30"][..],
                Some(Recurrence {
                    rule: Rule::Daily {
                        hour: 7,
                        minute: 30,
                    },
                    zone: "America/Toronto".into(),
                }),
            ),
            (
                &["every", "8h"][..],
                Some(Recurrence {
                    rule: Rule::Interval { minutes: 480 },
                    zone: "UTC".into(),
                }),
            ),
        ] {
            let parsed = Cli::try_parse_from(
                ["threadlane", "dreaming"]
                    .into_iter()
                    .chain(words.iter().copied())
                    .chain(["-p", "Build"]),
            )
            .unwrap();
            let Command::Dreaming {
                cadence, project, ..
            } = parsed.command
            else {
                panic!("wrong command")
            };
            assert_eq!(
                dreaming_request(&cadence, project, || Some("America/Toronto".into())).unwrap(),
                MemoryRequest::SetDreaming {
                    project: Some("Build".into()),
                    cadence: expected
                }
            );
        }
        for bad in [
            ["daily", "24:00"],
            ["daily", "7:20"],
            ["every", "0h"],
            ["every", "20m"],
            ["every", "4294967295h"],
        ] {
            assert!(dreaming_request(&bad.map(str::to_owned), None, || None).is_err());
        }
        let parsed =
            Cli::try_parse_from(["threadlane", "memory", "check", "-p", "Build", "-s", "work"])
                .unwrap();
        let Command::Operations(command) = parsed.command else {
            panic!("wrong command")
        };
        assert_eq!(
            operations_request(command),
            (
                Some("work".into()),
                OperationsRequest::CheckMemory {
                    project: Some("Build".into())
                }
            )
        );
    }
}

#[cfg(test)]
mod archive_cli_tests {
    use super::*;

    #[test]
    fn cli_parses_project_archive_unarchive_and_archived_listing() {
        let parse = |args: &[&str]| {
            Cli::try_parse_from(["threadlane"].into_iter().chain(args.iter().copied()))
                .unwrap()
                .command
        };
        assert!(matches!(
            parse(&["project", "archive", "API"]),
            Command::Project { command: ProjectCommand::Archive { name, space: None } }
                if name == "API"
        ));
        assert!(matches!(
            parse(&["project", "unarchive", "API", "-s", "work"]),
            Command::Project { command: ProjectCommand::Unarchive { name, space: Some(space) } }
                if name == "API" && space == "work"
        ));
        assert!(matches!(
            parse(&["projects", "--archived"]),
            Command::Projects { archived: true, .. }
        ));
        assert!(matches!(
            parse(&["projects"]),
            Command::Projects {
                archived: false,
                ..
            }
        ));
    }
}

/// `BACKEND=MODEL` from `--model`.
fn backend_skill(value: &str) -> Result<threadlane_core::model::SkillBinding, String> {
    let (backend, name) = value.split_once('=').ok_or("expected BACKEND=NAME")?;
    let backend = backend.parse::<BackendKind>().map_err(|e| e.to_string())?;
    if !threadlane_core::model::SkillBinding::valid_name(name) {
        return Err("invalid skill name".into());
    }
    Ok(threadlane_core::model::SkillBinding {
        backend,
        name: name.into(),
    })
}

fn backend_model(value: &str) -> Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(backend, model)| (backend.trim().to_owned(), model.trim().to_owned()))
        .ok_or_else(|| format!("{value:?} is not BACKEND=MODEL, for example claude=opus"))
}

fn confirm_deletion(
    kind: &str,
    name: &str,
    supplied: Option<String>,
    mut input: impl BufRead,
    mut output: impl Write,
) -> anyhow::Result<String> {
    let confirmed = match supplied {
        Some(typed) => typed,
        None => {
            write!(output, "Type {name:?} to confirm deletion: ")?;
            output.flush()?;
            let mut typed = String::new();
            input.read_line(&mut typed)?;
            if typed.ends_with('\n') {
                typed.pop();
                if typed.ends_with('\r') {
                    typed.pop();
                }
            }
            typed
        }
    };
    anyhow::ensure!(
        confirmed == name,
        "the confirmation must be the exact {kind} name {name:?}"
    );
    Ok(confirmed)
}

#[cfg(test)]
mod deletion_cli_tests {
    use super::*;

    #[test]
    fn deletion_prompt_accepts_only_the_exact_name() {
        let mut output = Vec::new();
        assert_eq!(
            confirm_deletion("project", "My API", None, &b"My API\r\n"[..], &mut output).unwrap(),
            "My API"
        );
        assert!(
            String::from_utf8(output)
                .unwrap()
                .contains("Type \"My API\"")
        );
        for wrong in [b"My API \n".as_slice(), b"my API\n", b""] {
            assert!(confirm_deletion("project", "My API", None, wrong, io::sink()).is_err());
        }
    }

    #[test]
    fn deletion_yes_requires_a_matching_value_and_skips_the_prompt() {
        let parse = |args| Cli::try_parse_from(args);
        let parsed = parse([
            "threadlane",
            "project",
            "delete",
            "My API",
            "--yes",
            "My API",
        ])
        .unwrap();
        let Command::Project {
            command: ProjectCommand::Delete { yes, name, .. },
        } = parsed.command
        else {
            panic!("expected delete");
        };
        let mut output = Vec::new();
        assert_eq!(
            confirm_deletion("project", &name, yes, &b""[..], &mut output).unwrap(),
            name
        );
        assert!(output.is_empty());
        assert!(
            confirm_deletion("project", &name, Some("Other".into()), &b""[..], io::sink()).is_err()
        );
        assert!(
            Cli::try_parse_from(["threadlane", "project", "delete", "My API", "--yes"]).is_err()
        );
        assert!(Cli::try_parse_from(["threadlane", "project", "delete", "My API", "-y"]).is_err());
    }
}
