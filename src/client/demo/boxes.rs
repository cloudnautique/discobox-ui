//! The offline demo's boxes, shells, files and sessions.

use super::{BOXES, DemoClient, Inner, box_usage, demo_shell, demo_workdir, ok};
use crate::client::{ClientError, Operation, Request, Result};
use crate::resources::GIB;
use serde_json::{Value, json};

impl DemoClient {
    pub(super) fn boxes(inner: &mut Inner, request: &Request, sandbox: String) -> Result<Vec<u8>> {
        match request.operation {
            Operation::DefaultProject => ok(
                json!({"id":"demo","name":"Personal workspace","default":true,"defaultPoolId":"local","defaultHarnessConfigId":"demo-harness"}),
            ),
            Operation::Sandboxes => {
                Self::settle_archiving(inner);
                let boxes: Vec<Value> = Self::all_boxes(inner)
                    .into_iter()
                    .map(|mut b| {
                        let (cpu, memory, data) = box_usage(&b);
                        b["runtime"]["resources"] = json!({"cpu":{"vcpus":cpu},"memory":{"currentBytes":memory,"residentBytes":0.75*memory},"storage":{"totalBytes":GIB+data,"sourcesBytes":GIB,"dataBytes":data},"processCount":12});
                        b
                    })
                    .collect();
                ok(json!({ "sandboxes": boxes }))
            }
            Operation::Sandbox => {
                Self::settle_archiving(inner);
                let mut b = Self::all_boxes(inner)
                    .into_iter()
                    .find(|b| b["id"] == sandbox.as_str())
                    .ok_or_else(|| ClientError::new("Task not found"))?;
                if b["runtime"]["runtimeState"] == "running" {
                    b["runtime"]["agentStatus"]["ports"] = json!([
                        {"port":6900,"protocol":"http","serviceId":"ai.discobox.desktop","serviceName":"Desktop"},
                        {"port":5173,"protocol":"http","serviceId":"web","serviceName":"Development server"},
                        {"port":5432,"protocol":"tcp"}
                    ]);
                }
                ok(b)
            }
            Operation::BoxAction => {
                let mut b = Self::all_boxes(inner)
                    .into_iter()
                    .find(|b| b["id"] == sandbox.as_str())
                    .ok_or_else(|| ClientError::new("Task not found"))?;
                match request.action.as_deref() {
                    Some("purge") => {
                        if b["runtime"]["displayState"] != "archived" {
                            return Err(ClientError::new("Only archived tasks can be purged from the desktop."));
                        }
                        inner.purged.insert(sandbox.clone());
                    }
                    Some("meta") => {
                        if let Some(name) = &request.name {
                            b["displayName"] = json!(name);
                            b["meta"]["name"] = json!(name);
                        }
                        if let Some(tags) = &request.tags {
                            b["meta"]["tags"] = json!(tags);
                        }
                    }
                    Some("rename") => b["displayName"] = json!(request.name.clone().unwrap_or_default()),
                    // A real server archives for a moment before it is archived, and refuses a
                    // purge in between; the desktop used to ask in that moment.
                    Some("archive") => {
                        inner.archiving_reads.remove(&sandbox);
                        b["runtime"] = json!({"state":"archiving","displayState":"archiving",
                            "stateChangedAt": chrono::Utc::now().to_rfc3339()})
                    }
                    Some("stop") | Some("unarchive") => {
                        b["runtime"] = json!({"state":"ready","runtimeState":"stopped"})
                    }
                    _ => b["runtime"] = json!({"state":"ready","runtimeState":"running"}),
                }
                inner.overrides.insert(sandbox, b);
                ok(json!({}))
            }
            // The demo's boxes have their source from the start.
            Operation::DeliverSource => ok(json!({})),
            Operation::CreateBox => {
                // `CreateSandboxBody.bindings`: a secret that doesn't exist fails the whole create.
                let bindings =
                    request.payload.as_ref().and_then(|p| p["bindings"].as_array()).cloned().unwrap_or_default();
                for binding in &bindings {
                    let known = inner
                        .made_secrets
                        .iter()
                        .any(|s| s["id"] == binding["secret"] || s["name"] == binding["secret"])
                        || binding["secret"] == "demo-github";
                    if !known {
                        return Err(ClientError::new("HTTP 404: no such secret."));
                    }
                }
                inner.created += 1;
                let mut b: Value = serde_json::from_str::<Value>(BOXES).expect("fixture")["sandboxes"][0].clone();
                b["id"] = json!(format!("demo-new-{}", inner.created));
                b["displayName"] = json!(request.name.clone().unwrap_or_else(|| "New demo task".into()));
                b["meta"] = json!({});
                if let Some(tags) = &request.tags {
                    b["meta"]["tags"] = json!(tags);
                }
                b["config"] = json!({"harnessConfigId": request.harness_id, "initialPrompt": request.prompt});
                if let Some(repository) = request.repository.as_deref().filter(|r| !r.is_empty()) {
                    b["config"]["source"] = json!({"url": repository});
                }
                b["discoboxApi"] = json!(request.discobox_api.unwrap_or(false));
                b["poolId"] = json!(request.pool_id.clone().unwrap_or_else(|| "local".into()));
                for mut binding in bindings {
                    binding["target"] = b["id"].clone();
                    inner.bindings.push(binding);
                }
                inner.new_boxes.push(b.clone());
                ok(b)
            }
            Operation::Execs => {
                let stopped = inner
                    .overrides
                    .get(&sandbox)
                    .map(|b| b["runtime"]["runtimeState"] != "running")
                    .unwrap_or(sandbox == "demo-api");
                let status = if stopped { "exited" } else { "running" };
                let workdir = demo_workdir(&sandbox);
                let mut rows = vec![
                    json!({"id":"agent-1","status":status,"command":["bash"],"startupCommand":["claude"],"workdir":workdir,"tty":true,"primary":true}),
                ];
                rows.extend(
                    std::iter::once("shell-1")
                        .chain(inner.shells.get(&sandbox).into_iter().flatten().map(String::as_str))
                        .filter(|id| !inner.closed_shells.contains(&(sandbox.clone(), (*id).to_string())))
                        .map(|id| demo_shell(id, status, workdir)),
                );
                rows.extend(inner.workspace_sessions.iter().filter_map(|((box_id, _), exec)| {
                    if box_id != &sandbox {
                        return None;
                    }
                    let mut exec = exec.clone();
                    exec["status"] = json!(status);
                    Some(exec)
                }));
                ok(json!({ "execs": rows }))
            }
            Operation::Services => ok(json!({"services":[
                {"id":"web","name":"Development server","description":"Vite preview","status":"running","ports":[5173]},
                {"id":"api","name":"API","description":"Local application API","status":"running","ports":[8080]}]})),
            Operation::Screen => {
                if let Some(session) =
                    request.exec_id.as_ref().and_then(|id| inner.workspace_sessions.get(&(sandbox.clone(), id.clone())))
                {
                    let lines = if session["metadata"]["tool"] == "ai.discobox.diff" {
                        vec![
                            "Changes",
                            "",
                            "diff --git a/README.md b/README.md",
                            if sandbox == "demo-api" {
                                "+ Verify API pagination."
                            } else {
                                "+ Add a demo workspace preview."
                            },
                        ]
                    } else {
                        vec!["Additional session", "", "Ready for your next message."]
                    };
                    let stopped = inner
                        .overrides
                        .get(&sandbox)
                        .map_or(sandbox == "demo-api", |b| b["runtime"]["runtimeState"] != "running");
                    return ok(json!({"rows":24,"cols":100,"lines":lines,"scrollback":[],"exited":stopped}));
                }
                let shell = request.exec_id.as_deref().is_some_and(|e| e.starts_with("shell-"));
                let created = inner.new_boxes.iter().find(|b| b["id"] == sandbox);
                let prompt = created.and_then(|b| b["config"]["initialPrompt"].as_str()).unwrap_or_default();
                let demo_prompt = format!("❯ {prompt}");
                let lines: Vec<&str> = if created.is_some() && !shell {
                    if prompt.trim().is_empty() {
                        vec!["Ready for your next message."]
                    } else {
                        // What Claude Code shows after a prompt: the answer, then its input box and
                        // a status line that is not an answer.
                        vec![
                            demo_prompt.as_str(),
                            "",
                            "● Hello! Ready for your next message.",
                            "",
                            "╭──────────────────────────────────────────╮",
                            "│ >                                        │",
                            "╰──────────────────────────────────────────╯",
                            "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
                        ]
                    }
                } else if shell {
                    vec![
                        "discobox /workspace/discobox",
                        "",
                        "$ git status",
                        "On branch feature/native-workspace",
                        "nothing to commit, working tree clean",
                        "",
                        "$ ",
                    ]
                } else {
                    vec![
                        "╭─ Claude Code ───────────────────────────────────────╮",
                        "│ /workspace/discobox                                │",
                        "╰────────────────────────────────────────────────────╯",
                        "",
                        "❯ Build a native workspace for our existing tasks.",
                        "",
                        "● I’ve reviewed the API and the client boundaries.",
                        "  Existing tasks remain available from every client.",
                        "",
                        "  ✓ Project and task navigation",
                        "  ✓ Services and terminal inspection",
                        "  ✓ Read-only by default",
                        "  Local: http://localhost:5173",
                        "",
                        "Ready for your next message.",
                        "",
                    ]
                };
                ok(
                    json!({"rows":24,"cols":100,"lines":lines,"scrollback":[],"title":"Native workspace","exited": inner.overrides.get(&sandbox).map_or(sandbox == "demo-api", |b| b["runtime"]["runtimeState"] != "running")}),
                )
            }
            Operation::NewShell => {
                let running = Self::all_boxes(inner)
                    .iter()
                    .any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
                if !running {
                    return Err(ClientError::new("Choose a running task to open a shell."));
                }
                inner.shell_counter += 1;
                let id = format!("shell-{}", inner.shell_counter + 1);
                let workdir = demo_workdir(&sandbox);
                inner.shells.entry(sandbox).or_default().push(id.clone());
                ok(demo_shell(&id, "running", workdir))
            }
            Operation::CloseShell | Operation::CloseTerminal => {
                let Some(id) = request.exec_id.as_deref().filter(|id| id.starts_with("shell-")) else {
                    return Err(ClientError::new("Only a live shell terminal can be closed."));
                };
                inner.closed_shells.insert((sandbox, id.to_string()));
                ok(json!({}))
            }
            Operation::Files => {
                let path = request.remote_path.as_deref().unwrap_or_else(|| demo_workdir(&sandbox));
                let entries = if path.ends_with("/src") {
                    vec![json!({"path":format!("{path}/lib.rs"),"name":"lib.rs","type":"file"})]
                } else {
                    vec![
                        json!({"path":format!("{path}/src"),"name":"src","type":"directory"}),
                        json!({"path":format!("{path}/README.md"),"name":"README.md","type":"file"}),
                    ]
                };
                ok(json!({"path":path,"entries":entries}))
            }
            Operation::Tools => ok(json!({"tools":[
                {"id":"ai.discobox.diff","name":"Changes","description":"Inspect your working tree and review changes.","runs":"sandbox"},
                {"id":"fresh","name":"Fresh","description":"Open a review terminal.","runs":"sandbox"},
                {"id":"desktop","name":"Desktop launcher","description":"Open the desktop viewer.","runs":"host"}
            ]})),
            Operation::Upload | Operation::Download => {
                Err(ClientError::new("File transfer is unavailable in the offline demo."))
            }
            Operation::OpenTool | Operation::NewAgent => {
                let running = Self::all_boxes(inner)
                    .iter()
                    .any(|b| b["id"] == sandbox && b["runtime"]["runtimeState"] == "running");
                if !running {
                    return Err(ClientError::new("Start this task to open a session."));
                }
                if request.operation == Operation::OpenTool
                    && !matches!(request.name.as_deref(), Some("ai.discobox.diff" | "fresh"))
                {
                    return Err(ClientError::new("Tool is unavailable or requires a host launcher."));
                }
                if request.action.as_deref() != Some("review")
                    && let Some(tool) = request.name.as_deref()
                    && let Some((_, session)) = inner.workspace_sessions.iter().find(|((box_id, _), s)| {
                        box_id == &sandbox && s["metadata"]["tool"] == tool && s["metadata"]["review"] != "true"
                    })
                {
                    return ok(session.clone());
                }
                inner.session_counter += 1;
                let id = format!("demo-session-{}", inner.session_counter);
                let mut session = json!({"id":id,"status":"running","command":["bash"],"tty":true});
                if let Some(tool) = &request.name {
                    session["metadata"] = json!({"tool":tool});
                    if request.action.as_deref() == Some("review") {
                        session["metadata"]["review"] = json!("true");
                    }
                } else {
                    session["currentHarnessId"] = json!("demo-harness");
                }
                inner.workspace_sessions.insert((sandbox, id), session.clone());
                ok(session)
            }
            _ => unreachable!("routed by `perform`"),
        }
    }
}
