//! The Timers capability of [`ClientCore`] (docs/milestone-8.md §2): your
//! routines, and the follow-ups and routines agents set.

use threadlane_core::client::{ApiError, TimerReply, TimerRequest};
use threadlane_core::ids::TimerId;
use threadlane_core::model::{PrWatch, Recurrence, Timer};

use crate::{ClientCore, ClientError, api_error, wrong_reply};

impl ClientCore {
    /// The timers of a project that have not ended, active or paused,
    /// oldest first. `space: None` means the only paired hub; `project:
    /// None` means the General project.
    ///
    /// # Errors
    ///
    /// No such hub, several hubs and none named, or the hub's error.
    pub async fn routines(
        &self,
        space: Option<&str>,
        project: Option<&str>,
    ) -> Result<Vec<Timer>, ClientError> {
        let request = TimerRequest::List {
            project: project.map(str::to_owned),
        };
        match self.timers(space, request).await? {
            (_, TimerReply::Timers { timers }) => Ok(timers),
            (space, _) => Err(wrong_reply(&space, "timers")),
        }
    }

    /// Creates a routine of yours in a project's lead lane, with a fresh
    /// request id. `space: None` means the only paired hub; `project: None`
    /// means the General project.
    ///
    /// # Errors
    ///
    /// No such hub, several hubs and none named, or the hub's error.
    pub async fn add_routine(
        &self,
        space: Option<&str>,
        project: Option<&str>,
        instruction: &str,
        recurrence: Recurrence,
    ) -> Result<Timer, ClientError> {
        self.add_routine_with_grace(space, project, instruction, recurrence, None)
            .await
    }

    /// Creates an owner routine with optional late-skip grace. Older hubs refuse
    /// the opt-in rather than creating a routine with a different policy.
    pub async fn add_routine_with_grace(
        &self,
        space: Option<&str>,
        project: Option<&str>,
        instruction: &str,
        recurrence: Recurrence,
        grace_minutes: Option<u16>,
    ) -> Result<Timer, ClientError> {
        let project = project.map(str::to_owned);
        let instruction = instruction.to_owned();
        let client_request_id = uuid::Uuid::new_v4().to_string();
        let request = match grace_minutes {
            Some(grace_minutes) => TimerRequest::CreateRoutineSkippingLate {
                project,
                instruction,
                recurrence,
                client_request_id,
                grace_minutes,
            },
            None => TimerRequest::CreateRoutine {
                project,
                instruction,
                recurrence,
                client_request_id,
            },
        };
        self.one_timer(space, request).await
    }

    /// Runs a saved routine immediately while preserving its cadence.
    pub async fn run_routine_once(
        &self,
        space: Option<&str>,
        timer: TimerId,
        client_request_id: String,
    ) -> Result<Timer, ClientError> {
        self.one_timer(
            space,
            TimerRequest::RunOnce {
                timer,
                client_request_id,
            },
        )
        .await
    }

    /// Pauses timer `timer` (its number, as `threadlane routines` lists it).
    ///
    /// # Errors
    ///
    /// No such hub or timer, several hubs and none named, or the hub's error.
    pub async fn pause_timer(
        &self,
        space: Option<&str>,
        timer: &str,
    ) -> Result<Timer, ClientError> {
        let timer = self.timer_id(space, timer)?;
        self.one_timer(space, TimerRequest::Pause { timer }).await
    }

    /// Makes routine `timer` a read-only watch of `pull_request`, so an
    /// occurrence that finds it as the last handled run saw it wakes nothing,
    /// or with `None` an ordinary routine again (#910).
    ///
    /// # Errors
    ///
    /// No such hub or timer, several hubs and none named, or the hub's error.
    pub async fn watch_pull_request(
        &self,
        space: Option<&str>,
        timer: &str,
        pull_request: Option<PrWatch>,
    ) -> Result<Timer, ClientError> {
        let timer = self.timer_id(space, timer)?;
        self.one_timer(
            space,
            TimerRequest::WatchPullRequest {
                timer,
                pull_request,
            },
        )
        .await
    }

    /// Names the cheap model that triages routine `timer` before each
    /// occurrence wakes the lead, and the backend that runs it (`None`: the
    /// hub machine's first free one), or with no model follows the
    /// project's setting for routines.
    ///
    /// # Errors
    ///
    /// No such hub or timer, several hubs and none named, or the hub's error.
    /// A backend the hub did not save, as a hub older than backend choice
    /// ignores it, is an error too.
    pub async fn set_routine_triage_model(
        &self,
        space: Option<&str>,
        timer: &str,
        model: Option<String>,
        backend: Option<threadlane_core::model::BackendKind>,
    ) -> Result<Timer, ClientError> {
        let timer = self.timer_id(space, timer)?;
        let saved = self
            .one_timer(
                space,
                TimerRequest::SetTriageModel {
                    timer,
                    model,
                    backend,
                },
            )
            .await?;
        if let Some(backend) = backend
            && saved.triage_backend != Some(backend)
        {
            let (name, _api) = self.target(space)?;
            return Err(api_error(
                &name,
                ApiError::Invalid(format!(
                    "the hub saved routine {timer}'s triage model but not the {backend} \
                     backend; it is older than choosing a triage backend, so update it"
                )),
            ));
        }
        Ok(saved)
    }

    /// Resumes a paused timer.
    ///
    /// # Errors
    ///
    /// No such hub or timer, several hubs and none named, or the hub's error.
    pub async fn resume_timer(
        &self,
        space: Option<&str>,
        timer: &str,
    ) -> Result<Timer, ClientError> {
        let timer = self.timer_id(space, timer)?;
        self.one_timer(space, TimerRequest::Resume { timer }).await
    }

    /// Cancels a timer for good.
    ///
    /// # Errors
    ///
    /// No such hub or timer, several hubs and none named, or the hub's error.
    pub async fn cancel_timer(
        &self,
        space: Option<&str>,
        timer: &str,
    ) -> Result<Timer, ClientError> {
        let timer = self.timer_id(space, timer)?;
        self.one_timer(space, TimerRequest::Cancel { timer }).await
    }

    fn timer_id(&self, space: Option<&str>, timer: &str) -> Result<TimerId, ClientError> {
        let (name, _api) = self.target(space)?;
        timer
            .trim()
            .parse()
            .ok()
            .filter(|id| *id > 0)
            .map(TimerId)
            .ok_or_else(|| {
                api_error(
                    &name,
                    ApiError::Invalid(format!("{timer:?} is not a timer number")),
                )
            })
    }

    async fn one_timer(
        &self,
        space: Option<&str>,
        request: TimerRequest,
    ) -> Result<Timer, ClientError> {
        match self.timers(space, request).await? {
            (_, TimerReply::Timer { timer }) => Ok(timer),
            (space, _) => Err(wrong_reply(&space, "timer")),
        }
    }

    async fn timers(
        &self,
        space: Option<&str>,
        request: TimerRequest,
    ) -> Result<(String, TimerReply), ClientError> {
        let (space, api) = self.target(space)?;
        let reply = api
            .timers(request)
            .await
            .map_err(|e| api_error(&space, e))?;
        Ok((space, reply))
    }
}
