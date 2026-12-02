//! Authenticated runner RPC. A worker key has no desktop-client permissions.
use std::{net::SocketAddr, sync::Arc, time::Duration};

use async_trait::async_trait;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use threadlane_core::{
    ids::{DecisionId, EventId, RunId, SessionId},
    link::{Begin, HubLink, HubMessage, LinkError, Perform, RunFailure},
    model::{BackendKind, Event, JournalEntry, Lease, MachineReport, RunOutcome},
    time::Timestamp,
    tools::ToolError,
};
use tokio::{sync::Mutex, task::JoinSet};

use super::{Connection, Endpoint, EndpointAddr, EndpointId, NOT_ADMITTED, SecretKey, VarInt};

pub(super) const RUNNER_ALPN: &[u8] = b"threadlane/runner/1";
const MAX_FRAME: usize = 32 * 1024 * 1024;
const RPC_TIMEOUT: Duration = Duration::from_secs(8);
const MESSAGE_WAIT: Duration = Duration::from_secs(4);

/// Resolves the authenticated worker key to its own hub link and nothing else.
#[async_trait]
pub trait RunnerGate: Send + Sync {
    async fn runner(&self, key: EndpointId) -> Option<Arc<dyn HubLink>>;
    async fn is_allowed(&self, key: EndpointId) -> bool;
}

macro_rules! wire {
    ($($variant:ident => $method:ident($($arg:ident: $ty:ty $(=> $own:tt)?),*) -> $ret:ty;)+) => {
        #[derive(Debug, Deserialize, Serialize)]
        enum Request {
            $($variant { $($arg: $ty),* },)+
            Tool { lease: Lease, run: RunId, call: Option<String>, name: String, args: Value },
            Next,
        }

        async fn dispatch(link: &dyn HubLink, req: Request) -> serde_json::Result<Vec<u8>> {
            match req {
                $(Request::$variant { $($arg),* } =>
                    serde_json::to_vec(&link.$method($(to_wire!($arg $(, $own)?)),*).await),)+
                Request::Tool { lease, run, call, name, args } =>
                    serde_json::to_vec(&link.call_tool(&lease, run, call.as_deref(), &name, &args).await),
                Request::Next => serde_json::to_vec(
                    &tokio::time::timeout(MESSAGE_WAIT, link.next_message()).await.ok().flatten()
                ),
            }
        }
    };
}
macro_rules! to_wire {
    ($arg:ident, ref) => {
        &$arg
    };
    ($arg:ident, opt) => {
        $arg.as_deref()
    };
    ($arg:ident) => {
        $arg
    };
}
wire! {
    Hello => hello(report: MachineReport => ref) -> ();
    Heartbeat => heartbeat(report: MachineReport => ref, leases: Vec<Lease> => ref) -> Vec<Lease>;
    Claim => request_work() -> Option<Lease>;
    Limit => max_parallel() -> Option<u32>;
    Pending => pending(lease: Lease => ref) -> Vec<Event>;
    LeftUnwoken => left_unwoken(lease: Lease => ref) -> bool;
    Begin => begin_run(lease: Lease => ref) -> Begin;
    Check => check_running(lease: Lease => ref) -> ();
    Fold => folded_in(lease: Lease => ref, run: RunId, events: Vec<EventId> => ref) -> ();
    Native => native_session(lease: Lease => ref, session: SessionId, native: String => ref) -> ();
    Append => append(lease: Lease => ref, entries: Vec<JournalEntry> => ref) -> ();
    Complete => complete(lease: Lease => ref, run: RunId, text: Option<String> => opt) -> RunOutcome;
    Account => account(lease: Lease => ref, backend: BackendKind, label: Option<String> => opt, resets: Option<Timestamp>) -> ();
    BeginPerform => begin_perform(lease: Lease => ref, run: RunId, decision: DecisionId) -> Perform;
    FinishPerform => finish_perform(lease: Lease => ref, run: RunId, decision: DecisionId, outcome: Value => ref) -> ();
    Fail => fail(lease: Lease => ref, run: RunId, failure: RunFailure => ref) -> ();
    Release => release(lease: Lease => ref) -> ();
}

pub(super) async fn serve(connection: Connection, gate: Arc<dyn RunnerGate>) {
    let key = connection.remote_id();
    let Some(link) = gate.runner(key).await else {
        connection.close(VarInt::from_u32(NOT_ADMITTED), b"runner not admitted");
        return;
    };
    let mut streams = JoinSet::new();
    loop {
        tokio::select! {
            stream = connection.accept_bi(), if streams.len() < 32 => {
                let Ok((mut send, recv)) = stream else { break };
                let link = Arc::clone(&link);
                let gate = gate.clone();
                let connection = connection.clone();
                streams.spawn(async move {
                    let answer = async {
                        let data = super::read_message(recv, MAX_FRAME).await.ok()?;
                        if !gate.is_allowed(key).await {
                            connection.close(VarInt::from_u32(NOT_ADMITTED), b"runner revoked");
                            return None;
                        }
                        let request = serde_json::from_slice(&data).ok()?;
                        let result = dispatch(link.as_ref(), request).await.ok()?;
                        if result.len() > MAX_FRAME {
                            return None;
                        }
                        send.write_all(&result).await.ok()?;
                        send.finish().ok()
                    };
                    let _ = tokio::time::timeout(RPC_TIMEOUT, answer).await;
                });
            }
            Some(_) = streams.join_next(), if !streams.is_empty() => {}
        }
    }
}

/// A runner dials a pinned hub key at an explicitly configured LAN address.
#[derive(Debug)]
pub struct RemoteRunnerLink {
    endpoint: Endpoint,
    hub: EndpointAddr,
    connection: Mutex<Option<Connection>>,
}

impl RemoteRunnerLink {
    /// Binds a client endpoint with the runner's private identity.
    pub async fn open(
        secret: SecretKey,
        hub_key: EndpointId,
        address: SocketAddr,
    ) -> std::io::Result<Self> {
        Self::for_hub(
            secret,
            EndpointAddr::new(hub_key).with_ip_addr(address),
            false,
        )
        .await
    }

    /// Use a persisted hub identity and all endpoints advertised in its invite.
    pub async fn for_hub(
        secret: SecretKey,
        hub: EndpointAddr,
        discovery: bool,
    ) -> std::io::Result<Self> {
        let endpoint = super::endpoint(secret, None, discovery, false).await?;
        Ok(Self {
            endpoint,
            hub,
            connection: Mutex::new(None),
        })
    }

    async fn call<T: DeserializeOwned>(&self, request: Request) -> Result<T, LinkError> {
        let request =
            serde_json::to_vec(&request).map_err(|e| LinkError::Rejected(e.to_string()))?;
        if request.len() > MAX_FRAME {
            return Err(LinkError::Rejected("runner request too large".into()));
        }
        let mut used_connection = None;
        let exchange = async {
            let connection = {
                let mut slot = self.connection.lock().await;
                if slot.as_ref().is_none_or(|c| c.close_reason().is_some()) {
                    *slot = Some(
                        super::dial(&self.endpoint, self.hub.clone(), RUNNER_ALPN)
                            .await
                            .map_err(|_| LinkError::Unreachable)?,
                    );
                }
                slot.as_ref().expect("connected").clone()
            };
            used_connection = Some(connection.clone());
            let (mut send, recv) = connection
                .open_bi()
                .await
                .map_err(|_| LinkError::Unreachable)?;
            send.write_all(&request)
                .await
                .map_err(|_| LinkError::Unreachable)?;
            send.finish().map_err(|_| LinkError::Unreachable)?;
            let answer = super::read_message(recv, MAX_FRAME)
                .await
                .map_err(|_| LinkError::Unreachable)?;
            serde_json::from_slice(&answer).map_err(|e| LinkError::Rejected(e.to_string()))
        };
        let result = tokio::time::timeout(RPC_TIMEOUT, exchange)
            .await
            .unwrap_or(Err(LinkError::Unreachable));
        if matches!(result, Err(LinkError::Unreachable))
            && let Some(connection) = used_connection
        {
            // Discard only this transport session. A later poll can redial.
            // Never replay this call: its write may have reached the hub.
            connection.close(VarInt::from_u32(0), b"runner RPC interrupted");
        }
        result
    }
}

#[async_trait]
impl HubLink for RemoteRunnerLink {
    fn fail_closed_on_heartbeat(&self) -> bool {
        true
    }
    async fn hello(&self, report: &MachineReport) -> Result<(), LinkError> {
        self.call(Request::Hello {
            report: report.clone(),
        })
        .await?
    }
    async fn heartbeat(
        &self,
        report: &MachineReport,
        leases: &[Lease],
    ) -> Result<Vec<Lease>, LinkError> {
        self.call(Request::Heartbeat {
            report: report.clone(),
            leases: leases.to_vec(),
        })
        .await?
    }
    async fn request_work(&self) -> Result<Option<Lease>, LinkError> {
        self.call(Request::Claim {}).await?
    }
    async fn max_parallel(&self) -> Result<Option<u32>, LinkError> {
        self.call(Request::Limit {}).await?
    }
    async fn pending(&self, lease: &Lease) -> Result<Vec<Event>, LinkError> {
        self.call(Request::Pending { lease: *lease }).await?
    }
    async fn left_unwoken(&self, lease: &Lease) -> Result<bool, LinkError> {
        self.call(Request::LeftUnwoken { lease: *lease }).await?
    }
    async fn begin_run(&self, lease: &Lease) -> Result<Begin, LinkError> {
        self.call(Request::Begin { lease: *lease }).await?
    }
    async fn check_running(&self, lease: &Lease) -> Result<(), LinkError> {
        self.call(Request::Check { lease: *lease }).await?
    }
    async fn folded_in(
        &self,
        lease: &Lease,
        run: RunId,
        events: &[EventId],
    ) -> Result<(), LinkError> {
        self.call(Request::Fold {
            lease: *lease,
            run,
            events: events.to_vec(),
        })
        .await?
    }
    async fn native_session(
        &self,
        lease: &Lease,
        session: SessionId,
        native: &str,
    ) -> Result<(), LinkError> {
        self.call(Request::Native {
            lease: *lease,
            session,
            native: native.into(),
        })
        .await?
    }
    async fn append(&self, lease: &Lease, entries: &[JournalEntry]) -> Result<(), LinkError> {
        self.call(Request::Append {
            lease: *lease,
            entries: entries.to_vec(),
        })
        .await?
    }
    async fn call_tool(
        &self,
        lease: &Lease,
        run: RunId,
        call: Option<&str>,
        name: &str,
        args: &Value,
    ) -> Result<Value, ToolError> {
        self.call(Request::Tool {
            lease: *lease,
            run,
            call: call.map(str::to_owned),
            name: name.into(),
            args: args.clone(),
        })
        .await
        .map_err(|_| ToolError::HubUnreachable)?
    }
    async fn complete(
        &self,
        lease: &Lease,
        run: RunId,
        text: Option<&str>,
    ) -> Result<RunOutcome, LinkError> {
        self.call(Request::Complete {
            lease: *lease,
            run,
            text: text.map(str::to_owned),
        })
        .await?
    }
    async fn account(
        &self,
        lease: &Lease,
        backend: BackendKind,
        label: Option<&str>,
        resets: Option<Timestamp>,
    ) -> Result<(), LinkError> {
        self.call(Request::Account {
            lease: *lease,
            backend,
            label: label.map(str::to_owned),
            resets,
        })
        .await?
    }
    async fn begin_perform(
        &self,
        lease: &Lease,
        run: RunId,
        decision: DecisionId,
    ) -> Result<Perform, LinkError> {
        self.call(Request::BeginPerform {
            lease: *lease,
            run,
            decision,
        })
        .await?
    }
    async fn finish_perform(
        &self,
        lease: &Lease,
        run: RunId,
        decision: DecisionId,
        outcome: &Value,
    ) -> Result<(), LinkError> {
        self.call(Request::FinishPerform {
            lease: *lease,
            run,
            decision,
            outcome: outcome.clone(),
        })
        .await?
    }
    async fn fail(&self, lease: &Lease, run: RunId, failure: &RunFailure) -> Result<(), LinkError> {
        self.call(Request::Fail {
            lease: *lease,
            run,
            failure: failure.clone(),
        })
        .await?
    }
    async fn release(&self, lease: &Lease) -> Result<(), LinkError> {
        self.call(Request::Release { lease: *lease }).await?
    }
    async fn next_message(&self) -> Option<HubMessage> {
        loop {
            match self.call(Request::Next).await {
                Ok(Some(message)) => return Some(message),
                Ok(None) => {}
                Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
            }
        }
    }
}
