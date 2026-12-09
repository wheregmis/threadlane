//! Offline coverage of the OpenCode run stream and session handling.
#![cfg(unix)]

use std::time::Duration;
use threadlane_backend_opencode::OpencodeBackend;
use threadlane_core::backend::{AgentBackend, BackendEvent, NativeSession, RunRequest};
use threadlane_testkit::script::write_executable;

fn request(dir: &std::path::Path, session: NativeSession) -> RunRequest {
    RunRequest {
        working_dir: dir.into(),
        prompt: "--looks like a flag".into(),
        images: Vec::new(),
        skills: Vec::new(),
        appended_instructions: "Be brief.".into(),
        model: Some("opencode/free".into()),
        session,
        tools: None,
        remove_builtin_tools: false,
        deny_rules: vec!["git push".into()],
        wall_time_limit: Duration::from_secs(5),
        max_turns: Some(1),
        single_use: false,
        stream_text: false,
    }
}

#[tokio::test]
async fn a_missing_session_is_reported_without_starting_a_run() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("opencode");
    write_executable(
        &program,
        r#"#!/bin/sh
if [ "$1" = session ]; then echo "Session not found: $4" >&2; exit 1; fi
touch started
"#,
    );
    let backend = OpencodeBackend::new(program);
    let session = NativeSession::Resume {
        id: "ses_gone".into(),
    };
    let mut run = backend.run(request(dir.path(), session)).await.unwrap();
    assert_eq!(run.next_event().await, Some(BackendEvent::SessionMissing));
    assert_eq!(run.next_event().await, None);
    assert!(!dir.path().join("started").exists());
}

#[tokio::test]
async fn a_run_streams_text_and_system_tools_then_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("opencode");
    write_executable(
        &program,
        r#"#!/bin/sh
if [ "$1" = session ]; then exit 0; fi
printf '%s\n' "$@" > args
printf '%s' "$OPENCODE_CONFIG_CONTENT" > config
echo 'log line'
echo '{"type":"step_start","sessionID":"ses_1","part":{}}'
echo '{"type":"tool_use","sessionID":"ses_1","part":{"id":"call_1","tool":"threadlane_send_message","state":{"status":"completed","input":{"text":"hi"},"output":"sent"}}}'
echo '{"type":"step_finish","sessionID":"ses_1","part":{"cost":0.5,"tokens":{"input":10,"output":2}}}'
echo '{"type":"text","sessionID":"ses_1","part":{"text":"done"}}'
echo '{"type":"step_finish","sessionID":"ses_1","part":{"cost":0.25,"tokens":{"input":5,"output":1}}}'
"#,
    );
    let backend = OpencodeBackend::new(program);
    let session = NativeSession::Resume { id: "ses_1".into() };
    let mut run = backend.run(request(dir.path(), session)).await.unwrap();
    let mut events = Vec::new();
    while let Some(event) = run.next_event().await {
        events.push(event);
    }
    assert_eq!(
        events,
        [
            BackendEvent::SessionStarted {
                native_session_id: "ses_1".into()
            },
            BackendEvent::ToolUse {
                call_id: Some("call_1".into()),
                name: "send_message".into(),
                input: serde_json::json!({"text":"hi"}),
            },
            BackendEvent::ToolResult {
                call_id: Some("call_1".into()),
                output: "sent".into(),
                is_error: false,
            },
            BackendEvent::Text {
                text: "done".into()
            },
            BackendEvent::Finished {
                final_text: Some("done".into()),
                usage: serde_json::json!({"input_tokens":15,"output_tokens":3,"cost":0.75}),
            },
        ]
    );
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    let args: Vec<_> = args.lines().collect();
    assert!(args.contains(&"--standalone"));
    assert_eq!(&args[args.len() - 2..], ["--", "--looks like a flag"]);
    let at = args.iter().position(|a| *a == "--session").unwrap();
    assert_eq!(args[at + 1], "ses_1");
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("config")).unwrap()).unwrap();
    let permission = &config["agent"]["threadlane-runner"]["permission"];
    assert_eq!(permission["bash"]["git push*"], "deny");
    assert_eq!(permission["*"], "allow");
    assert_eq!(config["instructions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn a_rate_limit_error_is_a_usage_limit() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("opencode");
    write_executable(
        &program,
        r#"#!/bin/sh
echo '{"type":"error","sessionID":"ses_1","error":{"type":"provider.rate-limit","message":"slow down"}}'
exit 1
"#,
    );
    let backend = OpencodeBackend::new(program);
    let session = NativeSession::Start { id: String::new() };
    let mut run = backend.run(request(dir.path(), session)).await.unwrap();
    assert_eq!(
        run.next_event().await,
        Some(BackendEvent::UsageLimit { resets_at: None })
    );
    assert_eq!(run.next_event().await, None);
}

#[tokio::test]
async fn an_image_is_saved_under_a_generated_name_whatever_its_display_name() {
    let dir = tempfile::tempdir().unwrap();
    let program = dir.path().join("opencode");
    write_executable(
        &program,
        r#"#!/bin/sh
printf '%s\n' "$@" > args
"#,
    );
    let backend = OpencodeBackend::new(program);
    let mut request = request(dir.path(), NativeSession::Start { id: String::new() });
    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    request.images = vec![threadlane_core::attachment::ImageAttachment::new(
        "/tmp/../../escape.png".into(),
        png,
    )];
    let mut run = backend.run(request).await.unwrap();
    while run.next_event().await.is_some() {}
    let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
    let args: Vec<_> = args.lines().collect();
    let at = args.iter().position(|a| *a == "--file").unwrap();
    assert!(args[at + 1].ends_with("/0.png"), "{}", args[at + 1]);
}
