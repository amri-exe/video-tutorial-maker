//! Pilot lewat OpenAI API (Responses API) dengan alat `computer`.
//!
//! Belum pernah diuji dengan kunci asli. Bentuk permintaan mengikuti panduan
//! "Computer use" OpenAI (dicek 21 Des 2026) dan dijaga oleh tes server tiruan.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::pilot::action::{parse_keys, Action, MouseButton, Point};
use crate::pilot::plan::{parse_plan, plan_schema, Plan, PlanInput};
use crate::pilot::safety::Usage;
use crate::pilot::screen::Capture;
use crate::providers::{ensure_success, http_client};
use crate::settings::Language;

use super::{
    parse_control, plan_system_prompt, plan_user_prompt, step_opening, step_system_prompt,
    tool_done_schema, tool_help_schema, Call, CallKind, CallResult, HelpKind, Outcome,
    PilotProvider, StepContext, StepSession, Turn, TOOL_DONE, TOOL_DONE_DESCRIPTION, TOOL_HELP,
    TOOL_HELP_DESCRIPTION,
};

const TIMEOUT: Duration = Duration::from_secs(180);
/// Akhiran id untuk permintaan persetujuan dari pemeriksaan keamanan OpenAI.
const SAFETY_SUFFIX: &str = "#safety";
/// OpenAI menggulir dalam piksel; "tangan" menggulir dalam klik roda.
const SCROLL_PX_PER_NOTCH: f64 = 100.0;

pub struct OpenAiPilot {
    http: reqwest::Client,
    api_key: String,
    model: String,
    url: String,
}

impl OpenAiPilot {
    pub fn new(api_key: String, model: &str, base_url: &str) -> AppResult<Self> {
        Ok(Self {
            http: http_client(TIMEOUT)?,
            api_key,
            model: model.to_string(),
            url: format!("{}/v1/responses", base_url.trim_end_matches('/')),
        })
    }

    async fn post(&self, body: &Value) -> AppResult<Value> {
        post(&self.http, &self.url, &self.api_key, body).await
    }
}

async fn post(http: &reqwest::Client, url: &str, api_key: &str, body: &Value) -> AppResult<Value> {
    let response = http
        .post(url)
        .bearer_auth(api_key)
        .json(body)
        .send()
        .await?;
    ensure_success(response)?
        .json()
        .await
        .map_err(|_| AppError::with_detail(ErrorCode::PilotBadReply, "decode"))
}

fn usage_of(response: &Value) -> Usage {
    let count = |key: &str| response["usage"][key].as_u64().unwrap_or(0);
    Usage {
        input_tokens: count("input_tokens"),
        output_tokens: count("output_tokens"),
    }
}

fn check_status(response: &Value) -> AppResult<()> {
    match response["status"].as_str() {
        Some("failed") | Some("incomplete") | Some("cancelled") => Err(AppError::with_detail(
            ErrorCode::PilotBadReply,
            response["status"].as_str().unwrap_or_default(),
        )),
        _ => Ok(()),
    }
}

/// Teks jawaban dari butir `message`. Penolakan menjadi galat.
fn output_text(response: &Value) -> AppResult<String> {
    let mut text = String::new();
    for item in response["output"].as_array().into_iter().flatten() {
        if item["type"] != "message" {
            continue;
        }
        for part in item["content"].as_array().into_iter().flatten() {
            match part["type"].as_str() {
                Some("refusal") => return Err(AppError::new(ErrorCode::PilotRefused)),
                Some("output_text") => text.push_str(part["text"].as_str().unwrap_or("")),
                _ => {}
            }
        }
    }
    Ok(text)
}

fn tools() -> Value {
    json!([
        { "type": "computer" },
        { "type": "function", "name": TOOL_DONE, "description": TOOL_DONE_DESCRIPTION,
          "parameters": tool_done_schema(), "strict": false },
        { "type": "function", "name": TOOL_HELP, "description": TOOL_HELP_DESCRIPTION,
          "parameters": tool_help_schema(), "strict": false }
    ])
}

#[async_trait]
impl PilotProvider for OpenAiPilot {
    async fn make_plan(&self, input: &PlanInput, language: Language) -> AppResult<(Plan, Usage)> {
        let body = json!({
            "model": self.model,
            "instructions": plan_system_prompt(language),
            "input": plan_user_prompt(input),
            "text": { "format": { "type": "json_schema", "name": "plan", "schema": plan_schema(), "strict": true } }
        });
        let response = self.post(&body).await?;
        check_status(&response)?;
        Ok((parse_plan(&output_text(&response)?)?, usage_of(&response)))
    }

    fn start_step(&self, context: &StepContext) -> Box<dyn StepSession> {
        Box::new(OpenAiSession {
            http: self.http.clone(),
            api_key: self.api_key.clone(),
            model: self.model.clone(),
            url: self.url.clone(),
            instructions: step_system_prompt(context),
            opening: Some(step_opening(context)),
            previous_response_id: None,
            computer_calls: HashMap::new(),
            approved_safety: HashSet::new(),
        })
    }
}

struct OpenAiSession {
    http: reqwest::Client,
    api_key: String,
    model: String,
    url: String,
    instructions: String,
    opening: Option<String>,
    previous_response_id: Option<String>,
    /// `call_id` → pemeriksaan keamanan yang menunggu persetujuan pengguna.
    computer_calls: HashMap<String, Vec<Value>>,
    /// `call_id` yang pemeriksaan keamanannya sudah disetujui pengguna.
    approved_safety: HashSet<String>,
}

fn image_url(capture: &Capture) -> String {
    format!("data:image/png;base64,{}", capture.png_base64)
}

impl OpenAiSession {
    fn input(
        &mut self,
        results: &[CallResult],
        note: Option<&str>,
        screen: Option<&Capture>,
    ) -> AppResult<Vec<Value>> {
        let mut items = Vec::new();
        let mut image_sent = false;
        for result in results {
            if let Some(call_id) = result.id.strip_suffix(SAFETY_SUFFIX) {
                if result.outcome == Outcome::Ok {
                    self.approved_safety.insert(call_id.to_string());
                }
                continue;
            }
            if let Some(checks) = self.computer_calls.remove(&result.id) {
                // Balasan `computer_call` selalu berupa screenshot terbaru.
                let capture = screen
                    .ok_or_else(|| AppError::with_detail(ErrorCode::PilotBadReply, "no_screen"))?;
                let mut item = json!({
                    "type": "computer_call_output",
                    "call_id": result.id,
                    "output": { "type": "computer_screenshot", "image_url": image_url(capture), "detail": "original" }
                });
                if !checks.is_empty() && self.approved_safety.remove(&result.id) {
                    item["acknowledged_safety_checks"] = Value::Array(checks);
                }
                items.push(item);
                image_sent = true;
            } else {
                let text = match &result.outcome {
                    Outcome::Ok => result.text.clone().unwrap_or_else(|| "OK".into()),
                    Outcome::Error(message) => format!("Error: {message}"),
                    Outcome::Skipped => {
                        "Not executed: an earlier action in this turn failed.".into()
                    }
                };
                items.push(
                    json!({ "type": "function_call_output", "call_id": result.id, "output": text }),
                );
            }
        }
        let mut content = Vec::new();
        if let Some(text) = self.opening.as_deref().or(note) {
            content.push(json!({ "type": "input_text", "text": text }));
        }
        if let (Some(capture), false) = (screen, image_sent) {
            content.push(json!({ "type": "input_image", "image_url": image_url(capture), "detail": "original" }));
        }
        if !content.is_empty() {
            items.push(json!({ "role": "user", "content": content }));
        }
        Ok(items)
    }
}

#[async_trait]
impl StepSession for OpenAiSession {
    async fn turn(
        &mut self,
        results: &[CallResult],
        note: Option<&str>,
        screen: Option<&Capture>,
    ) -> AppResult<Turn> {
        let input = self.input(results, note, screen)?;
        if input.is_empty() {
            return Err(AppError::with_detail(
                ErrorCode::PilotBadReply,
                "empty_turn",
            ));
        }
        let mut body = json!({
            "model": self.model,
            "instructions": self.instructions,
            "tools": tools(),
            "input": input,
        });
        if let Some(id) = &self.previous_response_id {
            body["previous_response_id"] = json!(id);
        }
        let response = post(&self.http, &self.url, &self.api_key, &body).await?;
        check_status(&response)?;
        output_text(&response)?;

        let (calls, pending) = parse_calls(&response);
        self.computer_calls.extend(pending);
        self.previous_response_id = response["id"].as_str().map(str::to_string);
        self.opening = None;
        Ok(Turn {
            calls,
            usage: usage_of(&response),
        })
    }
}

/// Membaca permintaan dari balasan. Hasil kedua: pemeriksaan keamanan per `call_id`.
fn parse_calls(response: &Value) -> (Vec<Call>, HashMap<String, Vec<Value>>) {
    let mut calls = Vec::new();
    let mut pending = HashMap::new();
    for item in response["output"].as_array().into_iter().flatten() {
        let Some(call_id) = item["call_id"].as_str() else {
            continue;
        };
        match item["type"].as_str() {
            Some("computer_call") => {
                let checks = item["pending_safety_checks"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                if !checks.is_empty() {
                    let reason = checks
                        .iter()
                        .filter_map(|check| check["message"].as_str())
                        .collect::<Vec<_>>()
                        .join(" ");
                    calls.push(Call {
                        id: format!("{call_id}{SAFETY_SUFFIX}"),
                        kind: CallKind::Help {
                            kind: HelpKind::Risky,
                            reason,
                            area: None,
                        },
                    });
                }
                // Bentuk sekarang: daftar `actions`. Bentuk lama: satu `action`.
                let raw: Vec<&Value> = match item["actions"].as_array() {
                    Some(list) => list.iter().collect(),
                    None => vec![&item["action"]],
                };
                let actions: Result<Vec<Action>, String> =
                    raw.into_iter().map(parse_action).collect();
                let kind = match actions {
                    Ok(actions) => CallKind::Actions(actions),
                    Err(message) => CallKind::Unsupported(message),
                };
                calls.push(Call {
                    id: call_id.to_string(),
                    kind,
                });
                pending.insert(call_id.to_string(), checks);
            }
            Some("function_call") => {
                let name = item["name"].as_str().unwrap_or("");
                let arguments = item["arguments"]
                    .as_str()
                    .and_then(|text| serde_json::from_str::<Value>(text).ok())
                    .unwrap_or(Value::Null);
                let kind = parse_control(name, &arguments)
                    .unwrap_or_else(|| CallKind::Unsupported(format!("unknown tool: {name}")));
                calls.push(Call {
                    id: call_id.to_string(),
                    kind,
                });
            }
            _ => {}
        }
    }
    (calls, pending)
}

fn point(value: &Value) -> Option<Point> {
    Some(Point::new(
        value["x"].as_f64()?.round() as i32,
        value["y"].as_f64()?.round() as i32,
    ))
}

fn notches(pixels: &Value) -> i32 {
    let pixels = pixels.as_f64().unwrap_or(0.0);
    if pixels == 0.0 {
        return 0;
    }
    let count = (pixels.abs() / SCROLL_PX_PER_NOTCH).round().max(1.0) as i32;
    if pixels < 0.0 {
        -count
    } else {
        count
    }
}

/// Menerjemahkan satu aksi alat `computer` OpenAI ke aksi bersama.
pub(crate) fn parse_action(action: &Value) -> Result<Action, String> {
    let need_point = || point(action).ok_or_else(|| "action needs x and y".to_string());
    match action["type"].as_str().unwrap_or("") {
        "screenshot" => Ok(Action::Screenshot),
        "click" => {
            let button = match action["button"].as_str().unwrap_or("left") {
                "left" => MouseButton::Left,
                "right" => MouseButton::Right,
                "wheel" | "middle" => MouseButton::Middle,
                other => return Err(format!("mouse button {other} is not available")),
            };
            let modifiers = match action["keys"].as_array() {
                Some(keys) if !keys.is_empty() => {
                    let names: Vec<&str> = keys.iter().filter_map(Value::as_str).collect();
                    parse_keys(&names)?
                }
                _ => Vec::new(),
            };
            Ok(Action::Click {
                at: Some(need_point()?),
                button,
                count: 1,
                modifiers,
            })
        }
        "double_click" => Ok(Action::Click {
            at: Some(need_point()?),
            button: MouseButton::Left,
            count: 2,
            modifiers: Vec::new(),
        }),
        "move" => Ok(Action::Move(need_point()?)),
        "scroll" => Ok(Action::Scroll {
            at: point(action),
            dx: notches(&action["scroll_x"]),
            dy: notches(&action["scroll_y"]),
        }),
        "drag" => {
            let path: Vec<Point> = action["path"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(point)
                .collect();
            if path.len() < 2 {
                return Err("drag needs a path of at least two points".into());
            }
            Ok(Action::Drag(path))
        }
        "keypress" => {
            let names: Vec<&str> = action["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            Ok(Action::Keys {
                combo: parse_keys(&names)?,
                repeat: 1,
            })
        }
        "type" => action["text"]
            .as_str()
            .map(|text| Action::Type(text.to_string()))
            .ok_or_else(|| "type needs text".to_string()),
        "wait" => Ok(Action::Wait { ms: 1_000 }),
        other => Err(format!("action {other} is not available on this computer")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pilot::action::Key;
    use crate::pilot::geometry::Scale;
    use crate::pilot::plan::PlanStep;
    use crate::providers::pilot::testing::MockServer;

    #[test]
    fn maps_computer_actions() {
        assert_eq!(
            parse_action(&json!({ "type": "click", "button": "left", "x": 405, "y": 157 })),
            Ok(Action::Click {
                at: Some(Point::new(405, 157)),
                button: MouseButton::Left,
                count: 1,
                modifiers: vec![],
            })
        );
        assert_eq!(
            parse_action(
                &json!({ "type": "click", "button": "right", "x": 1, "y": 2, "keys": ["CTRL"] })
            ),
            Ok(Action::Click {
                at: Some(Point::new(1, 2)),
                button: MouseButton::Right,
                count: 1,
                modifiers: vec![Key::CTRL],
            })
        );
        assert_eq!(
            parse_action(
                &json!({ "type": "scroll", "x": 10, "y": 20, "scroll_x": 0, "scroll_y": -340 })
            ),
            Ok(Action::Scroll {
                at: Some(Point::new(10, 20)),
                dx: 0,
                dy: -3
            })
        );
        assert_eq!(
            parse_action(&json!({ "type": "scroll", "x": 1, "y": 1, "scroll_y": 20 })),
            Ok(Action::Scroll {
                at: Some(Point::new(1, 1)),
                dx: 0,
                dy: 1
            })
        );
        assert_eq!(
            parse_action(&json!({ "type": "keypress", "keys": ["CTRL", "S"] })),
            Ok(Action::Keys {
                combo: vec![Key::CTRL, Key(0x53)],
                repeat: 1
            })
        );
        assert_eq!(
            parse_action(
                &json!({ "type": "drag", "path": [{ "x": 1, "y": 2 }, { "x": 30, "y": 40 }] })
            ),
            Ok(Action::Drag(vec![Point::new(1, 2), Point::new(30, 40)]))
        );
        assert_eq!(
            parse_action(&json!({ "type": "type", "text": "penguin" })),
            Ok(Action::Type("penguin".into()))
        );
        assert_eq!(
            parse_action(&json!({ "type": "wait" })),
            Ok(Action::Wait { ms: 1000 })
        );
        assert!(
            parse_action(&json!({ "type": "click", "button": "back", "x": 1, "y": 1 })).is_err()
        );
        assert!(parse_action(&json!({ "type": "click" })).is_err());
        assert!(parse_action(&json!({ "type": "teleport" })).is_err());
    }

    fn capture() -> Capture {
        Capture {
            png_base64: "QUJD".into(),
            scale: Scale::fit(1280, 720, 1280),
        }
    }

    fn context() -> StepContext {
        StepContext {
            number: 1,
            titles: vec!["Cari".into()],
            step: PlanStep {
                title: "Cari".into(),
                instruction: "Search penguin".into(),
                ..PlanStep::default()
            },
        }
    }

    fn pilot(server: &MockServer) -> OpenAiPilot {
        OpenAiPilot::new("kunci-uji".into(), "model-uji", &server.url).unwrap()
    }

    #[tokio::test]
    async fn step_session_follows_the_responses_protocol() {
        let first = json!({
            "id": "resp_1", "status": "completed",
            "output": [
                { "type": "reasoning", "id": "rs_1" },
                { "type": "computer_call", "call_id": "call_1", "status": "completed",
                  "actions": [{ "type": "click", "button": "left", "x": 405, "y": 157 },
                              { "type": "type", "text": "penguin" }] }
            ],
            "usage": { "input_tokens": 900, "output_tokens": 40 }
        });
        let second = json!({
            "id": "resp_2", "status": "completed",
            "output": [
                { "type": "function_call", "call_id": "call_2", "name": "step_done",
                  "arguments": "{\"summary\":\"Hasil tampil\"}" }
            ],
            "usage": { "input_tokens": 1100, "output_tokens": 20 }
        });
        let server = MockServer::start(vec![first.to_string(), second.to_string()]).await;
        let mut session = pilot(&server).start_step(&context());

        let turn = session.turn(&[], None, Some(&capture())).await.unwrap();
        assert_eq!(
            turn.usage,
            Usage {
                input_tokens: 900,
                output_tokens: 40
            }
        );
        assert_eq!(turn.calls.len(), 1);
        assert!(matches!(&turn.calls[0].kind, CallKind::Actions(actions) if actions.len() == 2));

        let turn = session
            .turn(&[CallResult::ok("call_1")], None, Some(&capture()))
            .await
            .unwrap();
        assert_eq!(
            turn.calls[0].kind,
            CallKind::Done {
                summary: "Hasil tampil".into()
            }
        );

        let requests = server.requests();
        assert_eq!(requests[0].path, "/v1/responses");
        assert_eq!(
            requests[0].header("authorization").as_deref(),
            Some("Bearer kunci-uji")
        );
        let body = &requests[0].body;
        assert_eq!(body["tools"][0], json!({ "type": "computer" }));
        assert_eq!(body["tools"][1]["name"], "step_done");
        assert!(body.get("previous_response_id").is_none());
        assert!(body["input"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Search penguin"));
        assert_eq!(
            body["input"][0]["content"][1]["image_url"],
            "data:image/png;base64,QUJD"
        );

        let body = &requests[1].body;
        assert_eq!(body["previous_response_id"], "resp_1");
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
        assert_eq!(body["input"][0]["type"], "computer_call_output");
        assert_eq!(body["input"][0]["call_id"], "call_1");
        assert_eq!(body["input"][0]["output"]["type"], "computer_screenshot");
        assert_eq!(body["input"][0]["output"]["detail"], "original");
    }

    #[tokio::test]
    async fn safety_checks_need_the_user_before_they_are_acknowledged() {
        let check =
            json!({ "id": "sc_1", "code": "malicious_instructions", "message": "Periksa dulu." });
        let first = json!({
            "id": "resp_1", "status": "completed",
            "output": [{ "type": "computer_call", "call_id": "call_1",
                         "pending_safety_checks": [check],
                         "actions": [{ "type": "click", "button": "left", "x": 1, "y": 1 }] }],
            "usage": {}
        });
        let done = json!({ "id": "resp_2", "status": "completed", "output": [], "usage": {} });
        let server = MockServer::start(vec![first.to_string(), done.to_string()]).await;
        let mut session = pilot(&server).start_step(&context());

        let turn = session.turn(&[], None, Some(&capture())).await.unwrap();
        assert_eq!(turn.calls.len(), 2);
        assert_eq!(turn.calls[0].id, "call_1#safety");
        assert_eq!(
            turn.calls[0].kind,
            CallKind::Help {
                kind: HelpKind::Risky,
                reason: "Periksa dulu.".into(),
                area: None
            }
        );

        let results = [CallResult::ok("call_1#safety"), CallResult::ok("call_1")];
        let turn = session
            .turn(&results, None, Some(&capture()))
            .await
            .unwrap();
        assert!(turn.calls.is_empty());
        let sent = &server.requests()[1].body["input"];
        assert_eq!(sent.as_array().unwrap().len(), 1);
        assert_eq!(sent[0]["acknowledged_safety_checks"][0]["id"], "sc_1");
    }

    #[tokio::test]
    async fn refusal_bad_status_and_http_errors() {
        let refusal = json!({ "id": "r", "status": "completed", "usage": {},
            "output": [{ "type": "message", "content": [{ "type": "refusal", "refusal": "no" }] }] });
        let incomplete = json!({ "id": "r", "status": "incomplete", "output": [], "usage": {} });
        let server = MockServer::start(vec![refusal.to_string(), incomplete.to_string()]).await;
        let pilot = pilot(&server);
        let mut session = pilot.start_step(&context());
        assert_eq!(
            session.turn(&[], None, Some(&capture())).await.unwrap_err(),
            AppError::new(ErrorCode::PilotRefused)
        );
        assert_eq!(
            session.turn(&[], None, Some(&capture())).await.unwrap_err(),
            AppError::with_detail(ErrorCode::PilotBadReply, "incomplete")
        );

        let server = MockServer::start_with_status(429, vec!["{}".into()]).await;
        let input = PlanInput::Topic { topic: "x".into() };
        assert_eq!(
            super::OpenAiPilot::new("k".into(), "m", &server.url)
                .unwrap()
                .make_plan(&input, Language::En)
                .await
                .unwrap_err(),
            AppError::new(ErrorCode::RateLimited)
        );
    }

    #[tokio::test]
    async fn make_plan_uses_structured_output() {
        let plan = json!({ "steps": [{ "title": "Open", "instruction": "Open Notepad", "narration": "Open it.",
            "onScreenText": "", "secret": false }] });
        let reply = json!({ "id": "r", "status": "completed",
            "output": [{ "type": "message", "content": [{ "type": "output_text", "text": plan.to_string() }] }],
            "usage": { "input_tokens": 10, "output_tokens": 5 } });
        let server = MockServer::start(vec![reply.to_string()]).await;
        let input = PlanInput::Steps {
            steps: vec!["Open Notepad".into()],
        };
        let (plan, usage) = pilot(&server)
            .make_plan(&input, Language::En)
            .await
            .unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(usage.total(), 15);
        let body = &server.requests()[0].body;
        assert_eq!(body["text"]["format"]["type"], "json_schema");
        assert_eq!(body["text"]["format"]["strict"], true);
        assert!(body["input"].as_str().unwrap().contains("1. Open Notepad"));
    }
}
