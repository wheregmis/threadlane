//! What the fifth stage's buttons ask of a hub: a new agent or a copy of
//! one, a repository, a task, cancelling a task, pausing a project, and
//! the notification settings. Each runs on the Tokio threads and reports
//! in the status area.

use std::sync::Arc;

use gpui_kit::*;
use threadlane_core::client::LaneTarget;
use threadlane_core::ids::{StandingRuleId, TaskId};
use threadlane_core::model::{Agent, Cell, Mode};
use threadlane_core::tools::Tier;
use threadlane_desktop::{Activity, add_repository, copy_agent, describe, mode_label};

use crate::{Desktop, Screen};

impl Desktop {
    /// Requests a lane stop, then reloads the screen with the hub's lane status.
    pub(crate) fn stop_lane(&mut self, space: String, target: LaneTarget, cx: &mut Context<Self>) {
        if !self.state.begin_stop(&space, &target) {
            return;
        }
        self.state
            .report(Activity::Working("Requesting a stop…".to_owned()));
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core.read().await.stop(Some(&space), target.clone()).await;
                (space, target, result)
            },
            |this, (space, target, result), cx| {
                this.state.finish_stop(&space, &target, result);
                this.load_screen(cx);
            },
            cx,
        );
        cx.notify();
    }

    /// Saves the draft entered in the focused space's pacing controls.
    pub(crate) fn save_pacing(&mut self, space: String, cx: &mut Context<Self>) {
        let values = self
            .pacing_inputs
            .each_ref()
            .map(|input| input.read(cx).value());
        let Some(pacing) = self
            .state
            .submit_pacing(&space, values.each_ref().map(|value| value.as_ref()))
        else {
            cx.notify();
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core.read().await.set_pacing(Some(&space), pacing).await;
                (space, result)
            },
            |this, (space, result), cx| {
                let saved = result.is_ok();
                this.state.finish_pacing(&space, result);
                if saved {
                    this.refresh(cx);
                }
            },
            cx,
        );
        cx.notify();
    }

    /// Saves a Team triage draft for a project, or with no project for the
    /// space's default; with `follow` the project follows the space's
    /// default (else the hub's) again, and the space follows the hub's.
    pub(crate) fn save_triage(
        &mut self,
        space: String,
        project: Option<String>,
        follow: bool,
        cx: &mut Context<Self>,
    ) {
        let values = self
            .triage_inputs
            .each_ref()
            .map(|input| input.read(cx).value());
        let fields = (!follow).then(|| values.each_ref().map(|value| value.as_ref()));
        let Some(triage) = self.state.submit_triage(&space, project.as_deref(), fields) else {
            cx.notify();
            return;
        };
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let core = core.read().await;
                let result = match &project {
                    Some(project) => core.set_triage(Some(&space), Some(project), triage).await,
                    None => core.set_space_triage(Some(&space), triage).await,
                };
                (space, project, result)
            },
            |this, (space, project, result), cx| {
                let failed = result.is_err();
                this.state.finish_triage(&space, project.as_deref(), result);
                if failed {
                    // The save may have committed with only its answer
                    // lost: read the setting again before any retry.
                    this.load_triage(space, project, cx);
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// Reads a project's lead wake triage, or with no project the space's
    /// default; an answer a save has overtaken is dropped.
    pub(crate) fn load_triage(
        &mut self,
        space: String,
        project: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let read = self.state.triage_read(&space, project.as_deref());
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let core = core.read().await;
                let setting = match &project {
                    Some(named) => core.triage(Some(&space), Some(named)).await,
                    None => core.space_triage(Some(&space)).await,
                };
                (space, project, setting)
            },
            move |this, (space, project, setting), cx| {
                this.state.apply_triage_read(space, project, read, setting);
                cx.notify();
            },
            cx,
        );
    }

    /// Opens the "+ New agent" form in `space` and lists its templates.
    pub(crate) fn open_agent_form(&mut self, space: String, cx: &mut Context<Self>) {
        self.state.open_agent_form(&space);
        self.load_agent_skills(space.clone(), None, cx);
        self.load_space_skills(space.clone(), cx);
        if self.state.models(&space).is_none() {
            self.sync_models(space.clone(), cx);
        }
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let templates = core.read().await.agent_templates(Some(&space)).await;
                (space, templates)
            },
            |this, (space, templates), _| this.state.templates_loaded(&space, templates),
            cx,
        );
        cx.notify();
    }

    /// Asks `space`'s hub for its backends' models and keeps the list.
    pub(crate) fn sync_models(&mut self, space: String, cx: &mut Context<Self>) {
        if self.state.models_syncing {
            return;
        }
        self.state.models_syncing = true;
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .models(Some(&space))
                    .await
                    .map_err(|e| describe(&e));
                (space, result)
            },
            |this, (space, result), _| {
                this.state.models_syncing = false;
                match result {
                    Ok(catalog) if catalog.1.is_empty() => {
                        this.state.models_synced(&space, catalog);
                        this.state
                            .report(Activity::Done(format!("Synced the models of {space}.")));
                    }
                    Ok(catalog) => {
                        let missed = catalog
                            .1
                            .iter()
                            .map(|kind| kind.as_str())
                            .collect::<Vec<_>>();
                        this.state.report(Activity::Failed(format!(
                            "Could not list the models of {}.",
                            missed.join(", ")
                        )));
                        this.state.models_synced(&space, catalog);
                    }
                    Err(error) => this
                        .state
                        .report(Activity::Failed(format!("Could not sync models: {error}"))),
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn load_agent_skills(
        &mut self,
        space: String,
        agent: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let result = core
                    .read()
                    .await
                    .installed_skills(Some(&space))
                    .await
                    .map_err(|e| describe(&e));
                (space, agent, result)
            },
            |this, (space, agent, result), _| {
                if let Some(name) = agent {
                    if let Some(edit) = this
                        .state
                        .agent_edit_mut()
                        .filter(|e| e.space == space && e.agent == name)
                    {
                        edit.installed_skills = Some(result);
                    }
                } else if this.state.agent_form().space.as_deref() == Some(&space) {
                    this.state.agent_form_mut().installed_skills = Some(result);
                }
            },
            cx,
        );
    }

    /// Asks the hub which workers of each project the open edit view shows
    /// can resolve skills (#882), again on every refresh so reconnects and
    /// stale reports show. Read-only: it starts no run. Waits while the
    /// agent's project assignments are still loading.
    pub(crate) fn load_worker_skills(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.state.agent_edit() else {
            return;
        };
        let (space, agent, instance) = (edit.space.clone(), edit.agent.clone(), edit.instance());
        let Some(projects) = self.state.worker_projects(&space, &agent) else {
            return;
        };
        if let Some(edit) = self.state.agent_edit_mut() {
            edit.set_worker_projects(projects.clone());
        }
        for project in projects {
            let core = Arc::clone(&self.core);
            let (space, instance) = (space.clone(), Arc::clone(&instance));
            self.run(
                async move {
                    let result = core
                        .read()
                        .await
                        .worker_skills(Some(&space), project.as_deref())
                        .await
                        .map_err(|e| describe(&e));
                    (project, result)
                },
                move |this, (project, result), _| {
                    if let Some(edit) = this
                        .state
                        .agent_edit_mut()
                        .filter(|e| e.is_instance(&instance))
                    {
                        edit.set_worker_skills(project.as_deref(), result);
                    }
                },
                cx,
            );
        }
    }

    /// Creates the agent the "+ New agent" form describes in `space`.
    pub(crate) fn create_agent(&mut self, space: String, cx: &mut Context<Self>) {
        let name = self.agent_name.read(cx).value().trim().to_owned();
        let role = self.agent_role.read(cx).value().trim().to_owned();
        let instructions = self.agent_instructions.read(cx).value().trim().to_owned();
        if name.is_empty() || role.is_empty() {
            self.state.report(Activity::Failed(
                "Give the agent a name and a role.".to_owned(),
            ));
            cx.notify();
            return;
        }
        let backends = self.state.agent_form().backends();
        let skills = self.state.agent_form().skills.clone();
        let playbooks = self.state.agent_form().playbooks.clone();
        let models = threadlane_core::model::BackendKind::ALL
            .iter()
            .zip(&self.agent_models)
            .filter(|(backend, _)| backends.is_empty() || backends.contains(backend))
            .filter_map(|(backend, field)| {
                let value = field.read(cx).value();
                let model = value.trim();
                (!model.is_empty()).then(|| (backend.as_str().to_owned(), model.to_owned()))
            })
            .collect();
        let core = Arc::clone(&self.core);
        self.state
            .report(Activity::Working(format!("Creating {name} in {space}…")));
        self.run(
            async move {
                let created = core
                    .read()
                    .await
                    .create_agent_profile_with_playbooks(
                        Some(&space),
                        &name,
                        &role,
                        &instructions,
                        &backends,
                        models,
                        skills,
                        playbooks,
                    )
                    .await;
                (space, created)
            },
            |this, (space, created), _| match created {
                Ok(agent) => {
                    this.state.report(Activity::Done(format!(
                        "Created {} in {space}. Add it from a project’s Team tab.",
                        agent.name
                    )));
                    this.state.agent_created(&space, agent);
                    this.clear_fields.extend(this.agent_models.iter().cloned());
                    this.clear_fields.extend([
                        this.agent_name.clone(),
                        this.agent_role.clone(),
                        this.agent_instructions.clone(),
                    ]);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Creates `agent`'s definition in the space `to`.
    pub(crate) fn copy_agent(&mut self, agent: Agent, to: String, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Copying {} to {to}…",
            agent.name
        )));
        self.run(
            async move {
                let copied = copy_agent(&*core.read().await, &agent, &to).await;
                (to, copied)
            },
            |this, (to, copied), _| match copied {
                Ok(agent) => {
                    this.state
                        .report(Activity::Done(format!("Copied {} to {to}.", agent.name)));
                    this.state.agent_created(&to, agent);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Registers the repository the "+ Add repository" form describes,
    /// once no other paired space has its remote.
    pub(crate) fn add_repository(
        &mut self,
        space: String,
        project: String,
        cx: &mut Context<Self>,
    ) {
        let name = self.repository_name.read(cx).value().to_string();
        let remote = self.repository_remote.read(cx).value().to_string();
        let branch = self.repository_branch.read(cx).value().to_string();
        if self.repository_hint.is_some() && branch.trim().is_empty() {
            self.state.report(Activity::Failed(
                "Enter the branch the hub should use.".into(),
            ));
            cx.notify();
            return;
        }
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Checking every space, then adding {} to {space} / {project}…",
            name.trim()
        )));
        self.run(
            async move {
                let added = add_repository(
                    &*core.read().await,
                    &space,
                    &project,
                    &name,
                    &remote,
                    &branch,
                )
                .await;
                (space, project, added)
            },
            |this, (space, project, added), _| match added {
                Ok(repository) => {
                    this.state.report(Activity::Done(format!(
                        "Added {} to {space} / {project}.",
                        repository.name
                    )));
                    this.state.repository_added(&space, &project, repository);
                    this.reset_repository_form();
                }
                Err(why) => this.state.report(Activity::Failed(why)),
            },
            cx,
        );
        cx.notify();
    }

    /// Creates the task the "+ New task" form describes, as yours.
    pub(crate) fn create_task(
        &mut self,
        space: String,
        project: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = self.task_title.read(cx).value().to_string();
        let goal = self.task_goal.read(cx).value().to_string();
        let spec = match self.state.task_spec(&space, &project, &title, &goal) {
            Ok(spec) => spec,
            Err(why) => {
                self.state.report(Activity::Failed(why));
                cx.notify();
                return;
            }
        };
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Creating a task in {space} / {project}…"
        )));
        let window = window.window_handle();
        let source = self.screen.clone();
        self.run(
            async move {
                let created = core.read().await.create_task(Some(&space), spec).await;
                (space, project, created)
            },
            move |this, (space, project, created), cx| match created {
                Ok(task) => {
                    this.state.report(Activity::Done(format!(
                        "Created {} in {space} / {project}.",
                        task.id
                    )));
                    if this.screen == source && this.state.task_form(&space, &project).is_some() {
                        let _gone = window.update(cx, |_, window, cx| {
                            this.restore_new_task_focus(window, cx);
                        });
                    }
                    this.state.task_created(&space, &project);
                    this.clear_fields
                        .extend([this.task_title.clone(), this.task_goal.clone()]);
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Cancels task `task` of `space`, once you confirmed.
    pub(crate) fn cancel_task(&mut self, space: String, task: TaskId, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.state
            .report(Activity::Working(format!("Cancelling {space} / {task}…")));
        self.run(
            async move {
                let cancelled = core
                    .read()
                    .await
                    .cancel_task(Some(&space), &task.to_string())
                    .await;
                (space, cancelled)
            },
            |this, (space, cancelled), cx| match cancelled {
                Ok(task) => {
                    this.state
                        .report(Activity::Done(format!("Cancelled {space} / {}.", task.id)));
                    this.state.task_cancelled(&space, task);
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn remove_task_dependency(
        &mut self,
        space: String,
        task: TaskId,
        prerequisite: TaskId,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Removing prerequisite {prerequisite}…"
        )));
        self.run(
            async move {
                core.read()
                    .await
                    .remove_task_dependency(Some(&space), task, prerequisite)
                    .await
            },
            move |this, result, cx| match result {
                Ok(_) => {
                    this.state.report(Activity::Done(format!(
                        "Removed {prerequisite} from {task}."
                    )));
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Queues failed task `task` of `space` again.
    pub(crate) fn retry_task(&mut self, space: String, task: TaskId, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.state
            .report(Activity::Working(format!("Retrying {space} / {task}…")));
        self.run(
            async move {
                let retried = core
                    .read()
                    .await
                    .retry_task(Some(&space), &task.to_string())
                    .await;
                (space, retried)
            },
            |this, (space, retried), cx| match retried {
                Ok(task) => {
                    this.state.report(Activity::Done(format!(
                        "Queued {space} / {} again.",
                        task.id
                    )));
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Archives finished task `task` of `space`, or unarchives it.
    pub(crate) fn set_task_archived(
        &mut self,
        space: String,
        task: TaskId,
        archived: bool,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "{} {space} / {task}…",
            if archived { "Archiving" } else { "Unarchiving" }
        )));
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_task_archived(Some(&space), &task.to_string(), archived)
                    .await;
                (space, set)
            },
            |this, (space, set), cx| match set {
                Ok(task) => {
                    this.state.report(Activity::Done(if task.is_archived() {
                        format!(
                            "Archived {space} / {}. It is off the board; search still finds it.",
                            task.id
                        )
                    } else {
                        format!("{space} / {} is back on the board.", task.id)
                    }));
                    this.refresh(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Sets how many versions `space` keeps of each note, skill and
    /// routine; `0` keeps all of them.
    pub(crate) fn set_version_retention(
        &mut self,
        space: String,
        versions: u32,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_version_retention(Some(&space), versions)
                    .await;
                (space, set)
            },
            |this, (space, set), cx| match set {
                Ok(versions) => {
                    this.state
                        .apply_version_retention(space.clone(), Ok(versions));
                    this.state.report(Activity::Done(if versions == 0 {
                        format!("{space} keeps every version.")
                    } else {
                        format!("{space} keeps the newest {versions} versions of each item.")
                    }));
                    this.refresh(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Sets after how many days `space` archives finished tasks; `0` is off.
    pub(crate) fn set_task_archiving(&mut self, space: String, days: u32, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_task_archiving(Some(&space), days)
                    .await;
                (space, set)
            },
            |this, (space, set), cx| match set {
                Ok(days) => {
                    this.state.apply_task_archiving(space.clone(), Ok(days));
                    this.state.report(Activity::Done(if days == 0 {
                        format!("{space} no longer archives finished tasks.")
                    } else {
                        format!("{space} archives finished tasks after {days} days.")
                    }));
                    this.refresh(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Turns streaming of the Lead's replies in `space` on or off (#860).
    pub(crate) fn set_reply_streaming(&mut self, space: String, on: bool, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_reply_streaming(Some(&space), on)
                    .await;
                (space, set)
            },
            |this, (space, set), cx| match set {
                Ok(on) => {
                    this.state.apply_reply_streaming(space.clone(), Ok(on));
                    this.state.report(Activity::Done(if on {
                        format!("{space} streams the lead's replies as they are written.")
                    } else {
                        format!("{space} shows the lead's replies when they are finished.")
                    }));
                    cx.notify();
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Gives queued task `task` of `space` to `agent`.
    pub(crate) fn reassign_task(
        &mut self,
        space: String,
        task: TaskId,
        agent: String,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Giving {space} / {task} to {agent}…"
        )));
        self.run(
            async move {
                let moved = core
                    .read()
                    .await
                    .reassign_task(Some(&space), &task.to_string(), &agent)
                    .await;
                (space, agent, moved)
            },
            |this, (space, agent, moved), cx| match moved {
                Ok(task) => {
                    this.state.report(Activity::Done(format!(
                        "Gave {space} / {} to {agent}.",
                        task.id
                    )));
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Attaches registered `repository` to task `task` of `space` so it can
    /// publish; the hub tells its agent and keeps its earlier work.
    pub(crate) fn attach_repository(
        &mut self,
        space: String,
        task: TaskId,
        repository: String,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Attaching {repository} to {space} / {task}…"
        )));
        self.run(
            async move {
                let attached = core
                    .read()
                    .await
                    .attach_repositories(Some(&space), &task.to_string(), vec![repository])
                    .await;
                (space, attached)
            },
            |this, (space, attached), cx| match attached {
                Ok(task) => {
                    this.state.report(Activity::Done(format!(
                        "Attached a repository to {space} / {}.",
                        task.id
                    )));
                    this.load_screen(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Pauses `project` of `space`, or resumes it.
    pub(crate) fn set_paused(
        &mut self,
        space: String,
        project: String,
        paused: bool,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        let doing = if paused { "Pausing" } else { "Resuming" };
        self.state
            .report(Activity::Working(format!("{doing} {space} / {project}…")));
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_paused(Some(&space), Some(&project), paused)
                    .await;
                (space, set)
            },
            |this, (space, set), _| match set {
                Ok(project) => {
                    let done = if project.paused {
                        "Paused; none of its work starts until you resume it."
                    } else {
                        "Resumed."
                    };
                    this.state.report(Activity::Done(format!(
                        "{space} / {}: {done}",
                        project.name
                    )));
                    this.state.project_updated(&space, project);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Archives or restores a project and updates the visible state.
    pub(crate) fn set_archived(
        &mut self,
        space: String,
        project: String,
        archived: bool,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        let doing = if archived { "Archiving" } else { "Unarchiving" };
        self.state
            .report(Activity::Working(format!("{doing} {space} / {project}…")));
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_archived(Some(&space), &project, archived)
                    .await;
                (space, set)
            },
            |this, (space, set), cx| match set {
                Ok(project) => {
                    let done = if project.archived {
                        "Archived"
                    } else {
                        "Unarchived"
                    };
                    this.state.report(Activity::Done(format!(
                        "{done} {space} / {}.",
                        project.name
                    )));
                    this.state.project_updated(&space, project);
                    this.refresh(cx);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Turns the notifications for decisions, or for system notices, on or
    /// off.
    pub(crate) fn set_notifications(&mut self, decisions: bool, on: bool, cx: &mut Context<Self>) {
        if let Err(why) = self.state.set_notifications(decisions, on) {
            self.state.report(Activity::Failed(why));
        }
        cx.notify();
    }
}

impl Desktop {
    /// Sets the ceiling of `project` in `space`.
    pub(crate) fn set_ceiling(
        &mut self,
        space: String,
        project: String,
        mode: Mode,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_ceiling(Some(&space), Some(&project), mode)
                    .await;
                (space, project, set)
            },
            move |this, (space, project, set), _| match set {
                Ok(ceiling) => {
                    this.state.ceiling_set(&space, &project, mode);
                    this.state.report(Activity::Done(format!(
                        "The ceiling of {space} / {project} is now {}.",
                        mode_label(ceiling)
                    )));
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Sets, or with `None` clears, the cell of `tier` for `agent` in
    /// `project` of `space`.
    pub(crate) fn set_override(
        &mut self,
        space: String,
        project: String,
        agent: String,
        tier: Tier,
        cell: Option<Cell>,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_override(Some(&space), Some(&project), &agent, tier, cell)
                    .await;
                (space, project, agent, set)
            },
            |this, (space, project, agent, set), _| match set {
                Ok(overrides) => {
                    this.state
                        .overrides_set(&space, &project, &agent, overrides);
                    this.state.report(Activity::Done(format!(
                        "Changed what {agent} may do in {space} / {project}."
                    )));
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Revokes standing rule `rule` of `space` once you confirmed.
    pub(crate) fn revoke_rule(
        &mut self,
        space: String,
        rule: StandingRuleId,
        cx: &mut Context<Self>,
    ) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let revoked = core
                    .read()
                    .await
                    .revoke_rule(Some(&space), &rule.to_string())
                    .await;
                (space, revoked)
            },
            |this, (space, revoked), _| match revoked {
                Ok(revoked) => {
                    this.state.rule_revoked(&space, &revoked);
                    this.state.report(Activity::Done(format!(
                        "Revoked rule {} of {}; its next matching call asks you again.",
                        revoked.rule.id, revoked.agent
                    )));
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Pauses the whole of `space`, or resumes it.
    pub(crate) fn set_space_paused(&mut self, space: String, paused: bool, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        let doing = if paused { "Pausing" } else { "Resuming" };
        self.state
            .report(Activity::Working(format!("{doing} {space}…")));
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_space_paused(Some(&space), paused)
                    .await;
                (space, set)
            },
            |this, (space, set), _| match set {
                Ok(paused) => {
                    let done = if paused {
                        "Paused; no new run starts until you resume it. Runs already going finish."
                    } else {
                        "Resumed; queued work starts."
                    };
                    this.state
                        .report(Activity::Done(format!("{space}: {done}")));
                    this.state.space_paused_set(&space, paused);
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    /// Sets the ceiling of `space` itself once you confirmed.
    pub(crate) fn set_space_ceiling(&mut self, space: String, mode: Mode, cx: &mut Context<Self>) {
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                let set = core
                    .read()
                    .await
                    .set_space_ceiling(Some(&space), mode)
                    .await;
                (space, set)
            },
            |this, (space, set), _| match set {
                Ok(ceiling) => {
                    this.state.space_ceiling_set(&space, ceiling);
                    this.state.report(Activity::Done(format!(
                        "The ceiling of {space} is now {}.",
                        mode_label(ceiling)
                    )));
                }
                Err(error) => this.state.report(Activity::Failed(describe(&error))),
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn load_space_skills(&self, space: String, cx: &mut Context<Self>) {
        let selected = self.state.skill_selected_slug(&space).map(str::to_owned);
        let core = Arc::clone(&self.core);
        self.run(
            async move {
                threadlane_desktop::load_skills(&*core.read().await, &space, selected).await
            },
            |this, loaded, _| {
                let space = loaded.space.clone();
                if let Some(content) = this.state.apply_skills(loaded) {
                    this.fill_editor_for(&space, content);
                }
            },
            cx,
        );
    }

    /// Fills the shared skill editor only while `space` is the one it shows,
    /// so a late result for another space can't replace the open skill.
    fn fill_editor_for(&mut self, space: &str, content: String) {
        if self.state.skills_space() == Some(space) {
            self.fill_skill_editor = Some(content);
        }
    }

    pub(crate) fn sync_selected_skill_editor(&mut self, space: &str) {
        if let Some(skill) = self.state.skill_selected(space) {
            self.fill_skill_editor = Some(skill.content.clone());
        }
    }

    pub(crate) fn open_skill(
        &mut self,
        space: String,
        slug: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if let Some(slug) = slug {
            if let Some(content) = self.state.open_skill_view(&space, &slug) {
                self.fill_skill_editor = Some(content);
            }
        } else {
            self.state.close_agent_edit();
            self.state.set_skills_space(&space);
            self.state
                .set_team_view_mode(threadlane_desktop::TeamViewMode::Skills);
            self.sync_selected_skill_editor(&space);
        }
        self.go(Screen::Agents(Some(space)), cx);
    }

    pub(crate) fn select_space_skill(
        &mut self,
        space: String,
        slug: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(content) = self.state.select_skill(&space, &slug) {
            self.fill_skill_editor = Some(content);
        }
        self.load_space_skills(space, cx);
        cx.notify();
    }

    pub(crate) fn start_new_space_skill(&mut self, space: String, cx: &mut Context<Self>) {
        self.state.start_new_skill(&space);
        self.fill_skill_slug = Some(String::new());
        self.fill_skill_editor = Some("# Skill Title\n\n- Checklist item\n".to_owned());
        cx.notify();
    }

    pub(crate) fn save_space_skill(&mut self, space: String, cx: &mut Context<Self>) {
        let creating = self.state.skill_creating(&space);
        let slug = if creating {
            self.skill_slug.read(cx).value().trim().to_ascii_lowercase()
        } else if let Some(selected) = self.state.skill_selected_slug(&space) {
            selected.to_owned()
        } else {
            return;
        };
        if !threadlane_core::memory::is_valid_skill_slug(&slug) {
            self.state.fail_skill_validation(
                &space,
                "Use a lowercase slug with letters, digits, '-' or '_' (no spaces or '/')."
                    .to_owned(),
            );
            cx.notify();
            return;
        }
        let content = self.skill_editor.read(cx).value().to_string();
        if content.trim().is_empty() {
            self.state.fail_skill_validation(
                &space,
                "Add Markdown instructions before saving the skill.".to_owned(),
            );
            cx.notify();
            return;
        }
        self.submit_skill_write(space, slug, content, cx);
    }

    pub(crate) fn save_starter_skill(
        &mut self,
        space: String,
        slug: String,
        content: String,
        cx: &mut Context<Self>,
    ) {
        self.submit_skill_write(space, slug, content, cx);
    }

    fn submit_skill_write(
        &mut self,
        space: String,
        slug: String,
        content: String,
        cx: &mut Context<Self>,
    ) {
        if !self.state.begin_skill_save(&space) {
            return;
        }
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Saving /skill:{slug} in {space}…"
        )));
        self.run(
            async move {
                threadlane_desktop::save_skill(&*core.read().await, &space, &slug, content).await
            },
            |this, changed, cx| {
                let space = changed.space.clone();
                match this.state.apply_skill_change(changed) {
                    Ok((note, next)) => {
                        this.state.report(Activity::Done(note));
                        if let Some(text) = next {
                            this.fill_editor_for(&space, text);
                        }
                        this.load_space_skills(space, cx);
                    }
                    Err(why) => this.state.report(Activity::Failed(why)),
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn delete_space_skill(
        &mut self,
        space: String,
        slug: String,
        cx: &mut Context<Self>,
    ) {
        if !self.state.begin_skill_save(&space) {
            return;
        }
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Deleting /skill:{slug} in {space}…"
        )));
        self.run(
            async move {
                threadlane_desktop::delete_skill(&*core.read().await, &space, &slug).await
            },
            |this, changed, cx| {
                let space = changed.space.clone();
                match this.state.apply_skill_change(changed) {
                    Ok((note, next)) => {
                        this.state.report(Activity::Done(note));
                        this.fill_editor_for(&space, next.unwrap_or_default());
                        this.load_space_skills(space, cx);
                    }
                    Err(why) => this.state.report(Activity::Failed(why)),
                }
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn restore_space_skill_version(
        &mut self,
        space: String,
        slug: String,
        version: i64,
        cx: &mut Context<Self>,
    ) {
        if !self.state.begin_skill_save(&space) {
            return;
        }
        let core = Arc::clone(&self.core);
        self.state.report(Activity::Working(format!(
            "Restoring /skill:{slug} v{version} in {space}…"
        )));
        self.run(
            async move {
                threadlane_desktop::restore_skill_version(
                    &*core.read().await,
                    &space,
                    &slug,
                    version,
                )
                .await
            },
            |this, changed, cx| {
                let space = changed.space.clone();
                match this.state.apply_skill_change(changed) {
                    Ok((note, next)) => {
                        this.state.report(Activity::Done(note));
                        if let Some(text) = next {
                            this.fill_editor_for(&space, text);
                        }
                        this.load_space_skills(space, cx);
                    }
                    Err(why) => this.state.report(Activity::Failed(why)),
                }
            },
            cx,
        );
        cx.notify();
    }
}
