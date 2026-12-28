use std::{sync::Arc, time::Duration};

use serde_json::json;
use threadlane_backend_opencode::OpencodeBackend;
use threadlane_core::backend::{AgentBackend, AskRequest};
use threadlane_testkit::conformance::Conformance;

/// The OpenCode 2 program, `THREADLANE_OPENCODE` or `opencode2`.
fn backend() -> OpencodeBackend {
    OpencodeBackend::new(
        std::env::var("THREADLANE_OPENCODE")
            .unwrap_or_else(|_| "opencode2".into())
            .into(),
    )
}

fn model() -> Option<String> {
    std::env::var("THREADLANE_OPENCODE_MODEL").ok()
}

#[tokio::test]
#[ignore = "uses the installed OpenCode 2 CLI and a live model"]
async fn real_opencode_runs_tools_and_resumes() {
    let backend = backend();
    assert!(backend.probe().await.unwrap().usable());
    let suite = Conformance {
        backend: Arc::new(backend),
        model: model(),
        new_session_id: String::new,
        limit: Duration::from_secs(180),
    };
    let work = tempfile::tempdir().unwrap();
    suite.run_with_tools_then_resume(work.path()).await;
}

#[tokio::test]
#[ignore = "uses the installed OpenCode 2 CLI and a live model"]
async fn real_opencode_refuses_each_denied_command() {
    let suite = Conformance {
        backend: Arc::new(backend()),
        model: model(),
        new_session_id: String::new,
        limit: Duration::from_secs(180),
    };
    let work = tempfile::tempdir().unwrap();
    suite.each_deny_rule_refuses_its_command(work.path()).await;
}

#[tokio::test]
#[ignore = "uses the installed OpenCode 2 CLI and a live model"]
async fn real_opencode_answers_a_structured_question() {
    let answer = backend()
        .ask(AskRequest {
            question: "Return ok set to true.".into(),
            answer_schema: json!({"type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"]}),
            model: model(),
            timeout: Duration::from_secs(90),
        })
        .await
        .unwrap();
    assert_eq!(answer, json!({"ok":true}));
}
