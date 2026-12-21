//! Hermes CLI/Interactive trajectory fixtures.

use openclaw_core::{
    SessionEvent, SessionEventKind as Kind, SessionKey, export::hermes_trajectory,
};
use serde_json::{Value, json};

fn events(kinds: impl IntoIterator<Item = Kind>) -> Vec<SessionEvent> {
    kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| {
            let mut event = SessionEvent::new(SessionKey::new("example"), "agent".into(), kind);
            event.timestamp = "2026-03-30T14:22:27.456789Z"
                .parse::<chrono::DateTime<chrono::Utc>>()
                .unwrap()
                + chrono::Duration::seconds(i.try_into().unwrap());
            event
        })
        .collect()
}

fn human(content: &str) -> Kind {
    Kind::MessageReceived {
        content: content.into(),
        attachments: vec![],
    }
}

fn assistant(content: &str, model: &str) -> Kind {
    Kind::AgentResponse {
        content: content.into(),
        model: model.into(),
        tokens: openclaw_core::types::TokenUsage::default(),
    }
}

fn call(name: &str, params: Value) -> Kind {
    Kind::ToolCalled {
        tool_name: name.into(),
        params,
    }
}

fn result(name: &str, result: Value) -> Kind {
    Kind::ToolResult {
        tool_name: name.into(),
        result,
        success: true,
    }
}

#[test]
fn export_hermes_complete_example() {
    // Hermes trajectory-format.md, "Complete Example", using only stored fields.
    let history = events([
        human("What Python version is installed?"),
        assistant("", "anthropic/claude-sonnet-4.6"),
        call("terminal", json!({"command": "python3 --version"})),
        result("terminal", json!("Python 3.11.6")),
        assistant("Python 3.11.6 is installed on this system.", ""),
    ]);
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/hermes_trajectory.json")).unwrap();
    pretty_assertions::assert_eq!(hermes_trajectory(&history, true), expected);
}

fn blocks(text: &str, tag: &str) -> Vec<Value> {
    let lines: Vec<_> = text.lines().collect();
    lines
        .chunks(3)
        .map(|block| {
            assert_eq!(block[0], format!("<{tag}>"));
            assert_eq!(block[2], format!("</{tag}>"));
            serde_json::from_str(block[1]).unwrap()
        })
        .collect()
}

#[test]
fn export_groups_calls_and_results_in_one_jsonl_record() {
    let text = "first \"line\"\nsecond line";
    let history = events([
        human(text),
        assistant("Checking", "first"),
        call("read", json!({"path": text})),
        call("list", json!(r#"{"limit":2}"#)),
        result("read", json!(text)),
        result("list", json!(r#"[{"name":"a"}]"#)),
        assistant("Done", "last"),
    ]);
    let line = format!("{}\n", hermes_trajectory(&history, false));
    assert_eq!(line.lines().count(), 1);
    let record: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(record["completed"], false);
    assert_eq!(record["model"], "last");
    let turns = record["conversations"].as_array().unwrap();
    let roles: Vec<_> = turns
        .iter()
        .map(|turn| turn["from"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["system", "human", "gpt", "tool", "gpt"]);
    assert_eq!(turns[1]["value"], text);
    let calls = turns[2]["value"]
        .as_str()
        .unwrap()
        .strip_prefix("<think>\n</think>\nChecking\n")
        .unwrap();
    assert_eq!(
        blocks(calls, "tool_call"),
        [
            json!({"name": "read", "arguments": {"path": text}}),
            json!({"name": "list", "arguments": {"limit": 2}}),
        ]
    );
    assert_eq!(
        blocks(turns[3]["value"].as_str().unwrap(), "tool_response"),
        [
            json!({"tool_call_id": "call_1", "name": "read", "content": text}),
            json!({"tool_call_id": "call_2", "name": "list", "content": [{"name":"a"}]}),
        ]
    );
    assert_eq!(turns[4]["value"], "<think>\n</think>\nDone");
}

#[test]
fn export_matches_results_by_name_then_call_order() {
    let history = events([
        call("read", Value::Null),
        call("list", json!("bad json")),
        call("read", json!([1])),
        result("list", json!({"count": 3})),
        result("read", json!("one")),
        result("read", json!("two")),
    ]);
    let record = hermes_trajectory(&history, false);
    let turns = &record["conversations"];
    let calls = turns[1]["value"]
        .as_str()
        .unwrap()
        .strip_prefix("<think>\n</think>\n")
        .unwrap();
    let calls = blocks(calls, "tool_call");
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|call| call["arguments"] == json!({})));
    let results = blocks(turns[2]["value"].as_str().unwrap(), "tool_response");
    assert_eq!(results[0]["content"], json!({"count": 3}));
    assert_eq!(results[0]["tool_call_id"], "call_2");
    assert_eq!(results[1]["tool_call_id"], "call_1");
    assert_eq!(results[2]["tool_call_id"], "call_3");
    assert_eq!(record["model"], "");
}

#[test]
fn export_does_not_match_calls_across_turns() {
    let history = events([
        call("read", json!({})),
        assistant("Retry", ""),
        call("read", json!({})),
        result("read", json!("ok")),
        result("read", json!("extra")),
    ]);
    let record = hermes_trajectory(&history, true);
    let results = blocks(
        record["conversations"][3]["value"].as_str().unwrap(),
        "tool_response",
    );
    assert_eq!(results[0]["tool_call_id"], "call_2");
    assert_eq!(results[1]["tool_call_id"], "unmatched_4");
    assert_eq!(hermes_trajectory(&[], false)["timestamp"], "");
}
