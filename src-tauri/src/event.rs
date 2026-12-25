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
    /// A subagent of the session began or ended.
    AgentStarted { id: String },
    AgentStopped { id: String },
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

    #[test]
    fn project_is_cwd_last_part() {
        assert_eq!(project_name(r"C:\x\sbypass"), "sbypass");
        assert_eq!(project_name(r"C:\x\sbypass\"), "sbypass");
        assert_eq!(project_name("/x/sbypass"), "sbypass");
    }
}
