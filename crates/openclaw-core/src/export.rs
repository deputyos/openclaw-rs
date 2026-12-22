//! Export stored session events for training and evaluation.

use std::collections::{HashMap, VecDeque};

use serde::Serialize;
use serde_json::{Value, json};

use crate::{SessionEvent, SessionEventKind};

const THINK: &str = "<think>\n</think>\n";
// Session events contain neither the original prompt nor tool definitions.
const SYSTEM: &str = "Tool definitions were not recorded.\n<tools>\n[]\n</tools>\n\
    Each <tool_call> contains a JSON object with a string name and an arguments object. \
    Results follow in <tool_response> blocks.";

#[derive(Serialize)]
struct Turn {
    from: &'static str,
    value: String,
}

fn append_block(turns: &mut Vec<Turn>, from: &'static str, tag: &str, body: &Value) {
    let block = format!("<{tag}>\n{body}\n</{tag}>");
    if let Some(turn) = turns.last_mut().filter(|turn| turn.from == from) {
        if !turn.value.ends_with('\n') {
            turn.value.push('\n');
        }
        turn.value.push_str(&block);
    } else {
        // A tool-only assistant turn may have no preceding AgentResponse.
        let value = if from == "gpt" {
            format!("{THINK}{block}")
        } else {
            block
        };
        turns.push(Turn { from, value });
    }
}

// Hermes decodes JSON objects and arrays embedded in strings, but keeps plain text.
fn structured(value: &Value) -> Value {
    if let Some(text) = value.as_str() {
        if let Ok(parsed @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(text) {
            return parsed;
        }
    }
    value.clone()
}

/// Build one Hermes CLI/Interactive trajectory from a single session in time order.
///
/// The last event supplies the timestamp and the latest nonblank assistant model
/// supplies the model. Missing metadata is represented by empty strings. The caller
/// decides whether the session completed successfully. Message and tool data are
/// exported without redaction.
#[must_use]
pub fn hermes_trajectory(events: &[SessionEvent], completed: bool) -> Value {
    let mut turns = vec![Turn {
        from: "system",
        value: SYSTEM.to_owned(),
    }];
    let mut model = "";
    let mut call_count = 0;
    // Events lack call IDs. Match results by name, FIFO within each assistant turn.
    let mut pending: HashMap<&str, VecDeque<usize>> = HashMap::new();

    for (index, event) in events.iter().enumerate() {
        match &event.kind {
            SessionEventKind::MessageReceived { content, .. } => {
                pending.clear();
                turns.push(Turn {
                    from: "human",
                    value: content.clone(),
                });
            }
            SessionEventKind::AgentResponse {
                content,
                model: name,
                ..
            } => {
                pending.clear();
                if !name.trim().is_empty() {
                    model = name;
                }
                turns.push(Turn {
                    from: "gpt",
                    value: format!("{THINK}{content}"),
                });
            }
            SessionEventKind::ToolCalled { tool_name, params } => {
                if turns.last().is_some_and(|turn| turn.from == "tool") {
                    pending.clear();
                }
                call_count += 1;
                pending.entry(tool_name).or_default().push_back(call_count);
                let mut arguments = structured(params);
                if !arguments.is_object() {
                    arguments = json!({});
                }
                append_block(
                    &mut turns,
                    "gpt",
                    "tool_call",
                    &json!({
                        "name": tool_name,
                        "arguments": arguments,
                    }),
                );
            }
            SessionEventKind::ToolResult {
                tool_name, result, ..
            } => {
                let id = pending
                    .get_mut(tool_name.as_str())
                    .and_then(VecDeque::pop_front)
                    .map_or_else(|| format!("unmatched_{index}"), |n| format!("call_{n}"));
                append_block(
                    &mut turns,
                    "tool",
                    "tool_response",
                    &json!({
                        "tool_call_id": id,
                        "name": tool_name,
                        "content": structured(result),
                    }),
                );
            }
            _ => {}
        }
    }

    json!({
        "conversations": turns,
        "timestamp": events.last().map(|event| event.timestamp.to_rfc3339()).unwrap_or_default(),
        "model": model,
        "completed": completed,
    })
}
