use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Agy,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Working,
    Waiting { tool: String, input: Value },
    ToolDone { tool: String, input: Value },
    Done { background: bool },
    Failed,
    Interrupted,
    Closed,
    /// A session began. Only its process matters.
    Opened,
    /// A subagent of the session began or ended.
    AgentStarted { id: String },
    AgentStopped { id: String },
    /// agy calls its model for the first time in a turn: for a new prompt, or because a background
    /// task has ended.
    TurnStarted,
    /// agy's status line says whether an approval is open, and whether agy has nothing to do. It
    /// repeats itself, and says so at `at` on a clock of its own.
    Approval { pending: bool, idle: bool, at: u64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub agent: Agent,
    pub session: String,
    pub project: String,
    pub kind: Kind,
}

/// Turns a Claude Code hook body into an event. `None` for bad or irrelevant bodies.
pub fn parse_claude(body: &[u8]) -> Option<Event> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let text = |key: &str| body.get(key).and_then(Value::as_str);
    let tool = || text("tool_name").map(str::to_owned);
    let input = || body.get("tool_input").cloned().unwrap_or(Value::Null);
    let agent_id = || text("agent_id").filter(|id| !id.is_empty()).map(str::to_owned);
    let kind = match text("hook_event_name")? {
        "UserPromptSubmit" => Kind::Working,
        "PermissionRequest" => Kind::Waiting { tool: tool()?, input: input() },
        "PreToolUse" if text("tool_name") == Some("AskUserQuestion") => {
            Kind::Waiting { tool: tool()?, input: input() }
        }
        "PostToolUse" | "PostToolUseFailure" => Kind::ToolDone { tool: tool()?, input: input() },
        "Stop" => Kind::Done {
            background: body
                .get("background_tasks")
                .and_then(Value::as_array)
                .is_some_and(|tasks| !tasks.is_empty()),
        },
        "StopFailure" => Kind::Failed,
        "Interrupt" => Kind::Interrupted,
        "SessionEnd" => Kind::Closed,
        "SessionStart" => Kind::Opened,
        "SubagentStart" => Kind::AgentStarted { id: agent_id()? },
        "SubagentStop" => Kind::AgentStopped { id: agent_id()? },
        _ => return None,
    };
    Some(Event {
        agent: Agent::Claude,
        session: text("session_id")?.to_owned(),
        project: project_name(text("cwd").unwrap_or_default()),
        kind,
    })
}

/// Turns what `relay.rs` passes on into an event and the process of agy. `None` for bad or
/// irrelevant bodies.
pub fn parse_agy(body: &[u8]) -> Option<(Event, u32)> {
    let body: Value = serde_json::from_slice(body).ok()?;
    let text = |key: &str| body.get(key).and_then(Value::as_str).filter(|text| !text.is_empty());
    let flag = |key: &str| body.get(key).and_then(Value::as_bool);
    let pid = u32::try_from(body.get("pid")?.as_u64()?).ok().filter(|pid| *pid != 0)?;
    let own = text("conversationId");
    let session = text("rootConversationId").or(own)?;
    // A subagent must neither end nor answer for the session.
    if own.is_some_and(|own| own != session) {
        return None;
    }
    let question = body.get("toolCall").and_then(|call| call.get("name")?.as_str()) == Some("ask_question");
    // Known by one name from here on, whoever asks.
    let tool = || "AskUserQuestion".to_owned();
    let kind = match text("hookEventName")? {
        // Counted from 0 in every turn.
        "PreInvocation" if body.get("invocationNum").and_then(Value::as_u64) == Some(0) => Kind::TurnStarted,
        "PreInvocation" => Kind::Working,
        "PreToolUse" if question => Kind::Waiting { tool: tool(), input: Value::Null },
        "PostToolUse" if question => Kind::ToolDone { tool: tool(), input: Value::Null },
        "Stop" => match text("terminationReason") {
            _ if flag("error") == Some(true) => Kind::Failed,
            Some("ERROR") => Kind::Failed,
            Some("USER_CANCELED") => Kind::Interrupted,
            _ => Kind::Done { background: flag("fullyIdle") == Some(false) },
        },
        "StatusLine" => Kind::Approval {
            pending: flag("pending")?,
            idle: flag("idle") == Some(true),
            at: body.get("at")?.as_u64()?,
        },
        _ => return None,
    };
    let project = project_name(text("cwd").unwrap_or_default());
    // Never the name of a session of Claude, whatever the id is.
    let session = format!("agy:{session}");
    Some((Event { agent: Agent::Agy, session, project, kind }, pid))
}

fn project_name(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[cfg(test)]
pub(crate) mod fixtures {
    macro_rules! fixture {
        ($name:ident, $file:literal) => {
            pub const $name: &[u8] =
                include_bytes!(concat!("../tests/fixtures/", $file, ".json"));
        };
    }
    fixture!(PROMPT, "user_prompt_submit");
    fixture!(STOP, "stop");
    fixture!(STOP_BACKGROUND, "stop_background");
    fixture!(PERMISSION_WRITE, "permission_request_write");
    fixture!(PERMISSION_QUESTION, "permission_request_question");
    fixture!(PRE_QUESTION, "pre_tool_use_question");
    fixture!(POST_WRITE, "post_tool_use_write");
    fixture!(POST_QUESTION, "post_tool_use_question");
    fixture!(INTERRUPT_DENIED, "interrupt_permission_denied");
    fixture!(INTERRUPT_STOP, "interrupt_stop");
    fixture!(STOP_FAILURE, "stop_failure.unobserved");
    fixture!(POST_FAILURE, "post_tool_use_failure.unobserved");
    fixture!(SESSION_END, "session_end.unobserved");
    fixture!(SUBAGENT_START, "subagent_start");
    fixture!(SUBAGENT_STOP, "subagent_stop");
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    #[test]
    fn parse_all_fixtures() {
        let kind = |body: &[u8]| {
            let event = parse_claude(body).expect("fixture must parse");
            assert_eq!(event.agent, Agent::Claude);
            assert_eq!(event.session, "11111111-2222-3333-4444-555555555555");
            assert_eq!(event.project, "sbypass");
            event.kind
        };
        assert_eq!(kind(PROMPT), Kind::Working);
        assert_eq!(kind(STOP), Kind::Done { background: false });
        assert_eq!(kind(STOP_BACKGROUND), Kind::Done { background: true });
        assert!(matches!(kind(PERMISSION_WRITE), Kind::Waiting { tool, .. } if tool == "Write"));
        for body in [PERMISSION_QUESTION, PRE_QUESTION] {
            assert!(matches!(kind(body), Kind::Waiting { tool, .. } if tool == "AskUserQuestion"));
        }
        assert!(matches!(kind(POST_WRITE), Kind::ToolDone { tool, .. } if tool == "Write"));
        assert!(
            matches!(kind(POST_QUESTION), Kind::ToolDone { tool, .. } if tool == "AskUserQuestion")
        );
        assert!(matches!(kind(POST_FAILURE), Kind::ToolDone { tool, .. } if tool == "Write"));
        assert_eq!(kind(INTERRUPT_DENIED), Kind::Interrupted);
        assert_eq!(kind(INTERRUPT_STOP), Kind::Interrupted);
        assert_eq!(kind(STOP_FAILURE), Kind::Failed);
        assert_eq!(kind(SESSION_END), Kind::Closed);
        let id = "a0000000000000001".to_owned();
        assert_eq!(kind(SUBAGENT_START), Kind::AgentStarted { id: id.clone() });
        assert_eq!(kind(SUBAGENT_STOP), Kind::AgentStopped { id });

        assert!(parse_claude(br#"{"session_id":"s","hook_event_name":"Notification"}"#).is_none());
        assert!(parse_claude(br#"{"session_id":"s","hook_event_name":"PreToolUse","tool_name":"Bash"}"#).is_none());
        assert!(parse_claude(b"{not json").is_none());
    }

    #[test]
    fn subagent_without_an_id_is_ignored() {
        for name in ["SubagentStart", "SubagentStop"] {
            for id in ["", r#","agent_id":"""#, r#","agent_id":7"#] {
                let body = format!(r#"{{"session_id":"s","hook_event_name":"{name}"{id}}}"#);
                assert!(parse_claude(body.as_bytes()).is_none(), "{body}");
            }
        }
    }

    /// What the relay sends, with the fields of `more` added or replaced.
    fn agy(event: &str, more: Value) -> Option<Kind> {
        let mut body = serde_json::json!({
            "pid": 7, "hookEventName": event, "conversationId": "c", "rootConversationId": "c",
            "cwd": r"C:\x\proje", "toolCall": { "name": null }, "terminationReason": null,
            "error": false, "fullyIdle": null,
        });
        for (key, value) in more.as_object().unwrap() {
            body[key] = value.clone();
        }
        let (event, pid) = parse_agy(body.to_string().as_bytes())?;
        assert_eq!((event.agent, event.session.as_str(), pid), (Agent::Agy, "agy:c", 7));
        assert_eq!(event.project, "proje");
        Some(event.kind)
    }

    #[test]
    fn agy_events() {
        use serde_json::json;
        let question = || json!({ "toolCall": { "name": "ask_question" } });
        let (tool, input) = ("AskUserQuestion".to_owned(), Value::Null);
        assert_eq!(agy("PreInvocation", json!({})), Some(Kind::Working));
        assert_eq!(agy("PreToolUse", question()), Some(Kind::Waiting { tool: tool.clone(), input: input.clone() }));
        assert_eq!(agy("PostToolUse", question()), Some(Kind::ToolDone { tool, input }));
        assert_eq!(agy("StatusLine", json!({ "pending": true, "at": 5 })), Some(Kind::Approval { pending: true, idle: false, at: 5 }));
        let idle = json!({ "pending": false, "idle": true, "at": 5 });
        assert_eq!(agy("StatusLine", idle), Some(Kind::Approval { pending: false, idle: true, at: 5 }));
        // Only the first call of the model in a turn starts one.
        for (number, expected) in [
            (json!(0), Kind::TurnStarted), (json!(1), Kind::Working), (json!(null), Kind::Working),
        ] {
            assert_eq!(agy("PreInvocation", json!({ "invocationNum": number })), Some(expected));
        }
        for (event, more) in [
            ("PreToolUse", json!({ "toolCall": { "name": "run_command" } })),
            ("PostToolUse", json!({})),
            ("PostInvocation", json!({})),
            ("SessionStart", json!({})),
            ("StatusLine", json!({ "at": 5 })),
            ("StatusLine", json!({ "pending": true })),
        ] {
            assert_eq!(agy(event, more.clone()), None, "{event} {more}");
        }
    }

    #[test]
    fn agy_stop_tells_how_it_ended() {
        use serde_json::json;
        let (done, busy) = (Kind::Done { background: false }, Kind::Done { background: true });
        for (more, expected) in [
            (json!({}), &done),
            (json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": true }), &done),
            (json!({ "terminationReason": "NO_TOOL_CALL", "fullyIdle": false }), &busy),
            (json!({ "terminationReason": "ERROR", "fullyIdle": false }), &Kind::Failed),
            (json!({ "terminationReason": "USER_CANCELED", "error": true }), &Kind::Failed),
            (json!({ "terminationReason": "NO_TOOL_CALL", "error": true }), &Kind::Failed),
            (json!({ "terminationReason": "USER_CANCELED", "fullyIdle": false }), &Kind::Interrupted),
        ] {
            assert_eq!(agy("Stop", more.clone()).as_ref(), Some(expected), "{more}");
        }
    }

    #[test]
    fn agy_subagents_and_strangers_are_ignored() {
        use serde_json::json;
        for event in ["PreInvocation", "PreToolUse", "PostToolUse", "Stop"] {
            let child = json!({ "conversationId": "d", "toolCall": { "name": "ask_question" } });
            assert_eq!(agy(event, child), None, "{event}");
        }
        // Either id alone will do.
        for missing in [json!(null), json!("")] {
            assert_eq!(agy("PreInvocation", json!({ "conversationId": missing })), Some(Kind::Working));
            assert_eq!(agy("PreInvocation", json!({ "rootConversationId": missing })), Some(Kind::Working));
        }
        assert_eq!(agy("Stop", json!({ "conversationId": null, "rootConversationId": null })), None);
        // Without its process the event is of no use.
        for pid in [json!(null), json!(0), json!(-1), json!("7"), json!(1u64 << 32)] {
            assert_eq!(agy("Stop", json!({ "pid": pid })), None, "{pid}");
        }
        assert!(parse_agy(b"{not json").is_none());
    }

    #[test]
    fn project_is_cwd_last_part() {
        assert_eq!(project_name(r"C:\x\sbypass"), "sbypass");
        assert_eq!(project_name(r"C:\x\sbypass\"), "sbypass");
        assert_eq!(project_name("/x/sbypass"), "sbypass");
    }
}
