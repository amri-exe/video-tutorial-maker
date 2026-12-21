//! Pilot lewat Claude API (Messages API) memakai SDK resmi `anthropic`.
//!
//! Aksi mouse/keyboard datang dari alat `computer_toolset_20260801`. Dua alat
//! kendali milik aplikasi (`step_done`, `need_human`) dikirim sebagai alat biasa.

use std::collections::HashSet;

use anthropic::types::messages::{
    Base64ImageSourceMediaType, CacheControl, ComputerHoldKeyConfig, ComputerLeftMouseDownConfig,
    ComputerLeftMouseUpConfig, ComputerToolset20260801, ComputerToolsetConfigs, ComputerZoomConfig,
    ContentBlock, ContentBlockParam, ImageBlockParam, ImageBlockParamSource, JsonOutputFormat,
    Message, MessageCreateParams, MessageParam, OutputConfig, StopReason, TextBlockParam, Tool,
    ToolInputSchema, ToolResultBlockParam, ToolResultBlockParamContentItem,
};
use anthropic::Client;
use async_trait::async_trait;
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::pilot::action::{parse_combo, Action, MouseButton, Point};
use crate::pilot::plan::{parse_plan, plan_schema, Plan, PlanInput};
use crate::pilot::safety::Usage;
use crate::pilot::screen::Capture;
use crate::settings::Language;

use super::{
    claude_error, parse_control, plan_system_prompt, plan_user_prompt, step_opening,
    step_system_prompt, tool_done_schema, tool_help_schema, Call, CallKind, CallResult, Outcome,
    PilotProvider, StepContext, StepSession, Turn, TOOL_DONE, TOOL_DONE_DESCRIPTION, TOOL_HELP,
    TOOL_HELP_DESCRIPTION,
};

const TOOLSET: &str = "computer";
const MAX_TOKENS: i64 = 8_000;
/// Teks wajib untuk aksi yang tidak dijalankan karena aksi sebelumnya gagal.
const SKIPPED_TEXT: &str = "Not executed: an earlier computer action in this turn failed.";

pub struct ClaudePilot {
    client: Client,
    model: String,
}

impl ClaudePilot {
    /// `base_url` hanya diisi oleh tes (server tiruan).
    pub fn new(api_key: String, model: &str, base_url: Option<&str>) -> AppResult<Self> {
        let mut builder = Client::builder().api_key(api_key);
        if let Some(url) = base_url {
            builder = builder.base_url(url);
        }
        let client = builder
            .build()
            .map_err(|_| AppError::invalid_field("apiKey"))?;
        Ok(Self {
            client,
            model: model.to_string(),
        })
    }
}

fn usage_of(reply: &Message) -> Usage {
    let count = |value: i64| u64::try_from(value).unwrap_or(0);
    let usage = &reply.usage;
    Usage {
        input_tokens: count(usage.input_tokens)
            + count(usage.cache_read_input_tokens.unwrap_or(0))
            + count(usage.cache_creation_input_tokens.unwrap_or(0)),
        output_tokens: count(usage.output_tokens),
    }
}

fn check_stop(reply: &Message) -> AppResult<()> {
    match reply.stop_reason {
        Some(StopReason::Refusal) => Err(AppError::new(ErrorCode::PilotRefused)),
        Some(StopReason::MaxTokens) => Err(AppError::with_detail(
            ErrorCode::PilotBadReply,
            "max_tokens",
        )),
        _ => Ok(()),
    }
}

/// Alat yang ditawarkan ke AI. Anggota toolset yang tidak didukung "tangan"
/// dimatikan, supaya AI tidak memintanya.
fn tools() -> (ComputerToolset20260801, Tool, Tool) {
    let configs = ComputerToolsetConfigs::new()
        .zoom(ComputerZoomConfig::new().enabled(false))
        .hold_key(ComputerHoldKeyConfig::new().enabled(false))
        .left_mouse_down(ComputerLeftMouseDownConfig::new().enabled(false))
        .left_mouse_up(ComputerLeftMouseUpConfig::new().enabled(false));
    let done = Tool::new(TOOL_DONE, ToolInputSchema::from_raw(tool_done_schema()))
        .description(TOOL_DONE_DESCRIPTION);
    let help = Tool::new(TOOL_HELP, ToolInputSchema::from_raw(tool_help_schema()))
        .description(TOOL_HELP_DESCRIPTION);
    (ComputerToolset20260801::new().configs(configs), done, help)
}

#[async_trait]
impl PilotProvider for ClaudePilot {
    async fn make_plan(&self, input: &PlanInput, language: Language) -> AppResult<(Plan, Usage)> {
        let params = MessageCreateParams::new(
            self.model.as_str(),
            [MessageParam::user(plan_user_prompt(input))],
            MAX_TOKENS,
        )
        .system(plan_system_prompt(language))
        .output_config(OutputConfig::new().format(JsonOutputFormat::new(plan_schema())));
        let reply = self
            .client
            .messages()
            .create(&params)
            .await
            .map_err(claude_error)?;
        check_stop(&reply)?;
        Ok((parse_plan(&reply.text())?, usage_of(&reply)))
    }

    fn start_step(&self, context: &StepContext) -> Box<dyn StepSession> {
        let (computer, done, help) = tools();
        let params =
            MessageCreateParams::new(self.model.as_str(), Vec::<MessageParam>::new(), MAX_TOKENS)
                .system(step_system_prompt(context))
                .add_tool(computer)
                .add_tool(done)
                .add_tool(help)
                // Awalan yang sama (petunjuk, alat, riwayat) dibaca dari cache: lebih murah.
                .cache_control(CacheControl::ephemeral());
        Box::new(ClaudeSession {
            client: self.client.clone(),
            params,
            opening: Some(step_opening(context)),
            toolset_calls: HashSet::new(),
            screenshot_calls: HashSet::new(),
        })
    }
}

struct ClaudeSession {
    client: Client,
    params: MessageCreateParams,
    opening: Option<String>,
    /// Panggilan milik toolset `computer`: hasilnya wajib membawa `toolset_name`.
    toolset_calls: HashSet<String>,
    /// Panggilan `screenshot`: hasilnya wajib berisi gambar.
    screenshot_calls: HashSet<String>,
}

fn image_block(capture: &Capture) -> ImageBlockParamSource {
    ImageBlockParamSource::base64(capture.png_base64.as_str(), Base64ImageSourceMediaType::Png)
}

impl ClaudeSession {
    fn user_message(
        &self,
        results: &[CallResult],
        note: Option<&str>,
        screen: Option<&Capture>,
    ) -> Vec<ContentBlockParam> {
        let mut blocks: Vec<ContentBlockParam> = Vec::new();
        let mut image_sent = false;
        for result in results {
            let mut block = ToolResultBlockParam::new(result.id.as_str());
            if self.toolset_calls.contains(&result.id) {
                block = block.toolset_name(TOOLSET);
            }
            let text = match &result.outcome {
                Outcome::Ok => result.text.clone().unwrap_or_else(|| "OK".into()),
                Outcome::Error(message) => message.clone(),
                Outcome::Skipped => SKIPPED_TEXT.into(),
            };
            block = block.add_block(ToolResultBlockParamContentItem::text(text));
            if result.outcome != Outcome::Ok {
                block = block.is_error(true);
            } else if self.screenshot_calls.contains(&result.id) {
                if let Some(capture) = screen {
                    block = block
                        .add_block(ToolResultBlockParamContentItem::image(image_block(capture)));
                    image_sent = true;
                }
            }
            blocks.push(block.into());
        }
        if let Some(text) = self.opening.as_deref().or(note) {
            blocks.push(TextBlockParam::new(text).into());
        }
        if let (Some(capture), false) = (screen, image_sent) {
            blocks.push(ImageBlockParam::new(image_block(capture)).into());
        }
        blocks
    }
}

#[async_trait]
impl StepSession for ClaudeSession {
    async fn turn(
        &mut self,
        results: &[CallResult],
        note: Option<&str>,
        screen: Option<&Capture>,
    ) -> AppResult<Turn> {
        let content = self.user_message(results, note, screen);
        if content.is_empty() {
            return Err(AppError::with_detail(
                ErrorCode::PilotBadReply,
                "empty_turn",
            ));
        }
        // Riwayat baru disimpan setelah balasan diterima, supaya giliran yang
        // gagal bisa diulang tanpa menggandakan pesan.
        let params = self.params.clone().add_message(MessageParam::user(content));
        let mut reply = self
            .client
            .messages()
            .create(&params)
            .await
            .map_err(claude_error)?;
        check_stop(&reply)?;
        let usage = usage_of(&reply);

        let mut calls = Vec::new();
        for call in reply.tool_uses() {
            let kind = if call.toolset_name.as_deref() == Some(TOOLSET) {
                self.toolset_calls.insert(call.id.clone());
                match parse_computer(&call.name, &call.input) {
                    Ok(action) => {
                        if action == Action::Screenshot {
                            self.screenshot_calls.insert(call.id.clone());
                        }
                        CallKind::Actions(vec![action])
                    }
                    Err(message) => CallKind::Unsupported(message),
                }
            } else {
                parse_control(&call.name, &call.input).unwrap_or_else(|| {
                    CallKind::Unsupported(format!("unknown tool: {}", call.name))
                })
            };
            calls.push(Call {
                id: call.id.clone(),
                kind,
            });
        }

        // API menolak blok teks kosong saat balasan dikirim ulang.
        reply.content.retain(|block| match block {
            ContentBlock::Text(text) => !text.text.is_empty(),
            _ => true,
        });
        self.params = params.add_message(reply);
        self.opening = None;
        Ok(Turn { calls, usage })
    }
}

fn point(input: &Value, key: &str) -> Option<Point> {
    let items = input.get(key)?.as_array()?;
    match items.as_slice() {
        [x, y] => Some(Point::new(
            x.as_f64()?.round() as i32,
            y.as_f64()?.round() as i32,
        )),
        _ => None,
    }
}

fn text<'a>(input: &'a Value, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

/// Menerjemahkan satu anggota toolset `computer` ke aksi bersama.
pub(crate) fn parse_computer(name: &str, input: &Value) -> Result<Action, String> {
    let click = |button: MouseButton, count: u8| -> Result<Action, String> {
        let modifiers = match text(input, "text").map(str::trim) {
            Some(combo) if !combo.is_empty() => parse_combo(combo)?,
            _ => Vec::new(),
        };
        Ok(Action::Click {
            at: point(input, "coordinate"),
            button,
            count,
            modifiers,
        })
    };
    match name {
        "screenshot" => Ok(Action::Screenshot),
        "cursor_position" => Ok(Action::CursorPosition),
        "left_click" => click(MouseButton::Left, 1),
        "right_click" => click(MouseButton::Right, 1),
        "middle_click" => click(MouseButton::Middle, 1),
        "double_click" => click(MouseButton::Left, 2),
        "triple_click" => click(MouseButton::Left, 3),
        "mouse_move" => point(input, "coordinate")
            .map(Action::Move)
            .ok_or_else(|| "mouse_move needs coordinate [x, y]".to_string()),
        "left_click_drag" => match (point(input, "start_coordinate"), point(input, "coordinate")) {
            (Some(start), Some(end)) => Ok(Action::Drag(vec![start, end])),
            _ => Err("left_click_drag needs start_coordinate and coordinate".into()),
        },
        "scroll" => {
            let amount = input
                .get("scroll_amount")
                .and_then(Value::as_f64)
                .map_or(3, |number| number.round().max(1.0) as i32);
            let (dx, dy) = match text(input, "scroll_direction") {
                Some("up") => (0, -amount),
                Some("down") => (0, amount),
                Some("left") => (-amount, 0),
                Some("right") => (amount, 0),
                _ => return Err("scroll needs scroll_direction up, down, left or right".into()),
            };
            Ok(Action::Scroll {
                at: point(input, "coordinate"),
                dx,
                dy,
            })
        }
        "type" => text(input, "text")
            .map(|value| Action::Type(value.to_string()))
            .ok_or_else(|| "type needs text".to_string()),
        "key" => {
            let combo = parse_combo(text(input, "text").unwrap_or(""))?;
            let repeat = input
                .get("repeat")
                .and_then(Value::as_u64)
                .map_or(1, |count| count.clamp(1, 100) as u32);
            Ok(Action::Keys { combo, repeat })
        }
        "wait" => {
            let seconds = input.get("duration").and_then(Value::as_f64).unwrap_or(1.0);
            Ok(Action::Wait {
                ms: (seconds.max(0.0) * 1000.0) as u64,
            })
        }
        other => Err(format!("{other} is not available on this computer")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::pilot::action::Key;
    use crate::pilot::geometry::Scale;
    use crate::pilot::plan::PlanStep;
    use crate::providers::pilot::testing::MockServer;
    use crate::providers::pilot::HelpKind;

    #[test]
    fn maps_toolset_members_to_actions() {
        assert_eq!(
            parse_computer("screenshot", &json!({})),
            Ok(Action::Screenshot)
        );
        assert_eq!(
            parse_computer("left_click", &json!({ "coordinate": [640, 360] })),
            Ok(Action::Click {
                at: Some(Point::new(640, 360)),
                button: MouseButton::Left,
                count: 1,
                modifiers: vec![],
            })
        );
        assert_eq!(
            parse_computer(
                "triple_click",
                &json!({ "coordinate": [1, 2], "text": "shift" })
            ),
            Ok(Action::Click {
                at: Some(Point::new(1, 2)),
                button: MouseButton::Left,
                count: 3,
                modifiers: vec![Key::SHIFT],
            })
        );
        assert_eq!(
            parse_computer("right_click", &json!({})),
            Ok(Action::Click {
                at: None,
                button: MouseButton::Right,
                count: 1,
                modifiers: vec![]
            })
        );
        assert_eq!(
            parse_computer(
                "left_click_drag",
                &json!({ "start_coordinate": [10, 10], "coordinate": [200, 10] })
            ),
            Ok(Action::Drag(vec![Point::new(10, 10), Point::new(200, 10)]))
        );
        assert_eq!(
            parse_computer(
                "scroll",
                &json!({ "scroll_direction": "up", "scroll_amount": 5, "coordinate": [3, 4] })
            ),
            Ok(Action::Scroll {
                at: Some(Point::new(3, 4)),
                dx: 0,
                dy: -5
            })
        );
        assert_eq!(
            parse_computer("key", &json!({ "text": "ctrl+s", "repeat": 2 })),
            Ok(Action::Keys {
                combo: vec![Key::CTRL, Key(0x53)],
                repeat: 2
            })
        );
        assert_eq!(
            parse_computer("type", &json!({ "text": "Halo" })),
            Ok(Action::Type("Halo".into()))
        );
        assert_eq!(
            parse_computer("wait", &json!({ "duration": 2 })),
            Ok(Action::Wait { ms: 2000 })
        );
        assert!(parse_computer("zoom", &json!({ "region": [0, 0, 1, 1] })).is_err());
        assert!(parse_computer("mouse_move", &json!({})).is_err());
        assert!(parse_computer("key", &json!({ "text": "ctrl+nope" })).is_err());
        assert!(parse_computer("scroll", &json!({})).is_err());
    }

    fn message(content: Value, stop_reason: &str) -> String {
        json!({
            "id": "msg_uji",
            "type": "message",
            "role": "assistant",
            "model": "model-uji",
            "content": content,
            "stop_reason": stop_reason,
            "stop_sequence": null,
            "usage": { "input_tokens": 1200, "output_tokens": 80, "cache_read_input_tokens": 300 }
        })
        .to_string()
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
            titles: vec!["Buka Notepad".into()],
            step: PlanStep {
                title: "Buka Notepad".into(),
                instruction: "Open Notepad".into(),
                ..PlanStep::default()
            },
        }
    }

    #[tokio::test]
    async fn step_session_speaks_the_toolset_protocol() {
        let first = message(
            json!([
                { "type": "text", "text": "" },
                { "type": "tool_use", "id": "toolu_1", "name": "left_click", "toolset_name": "computer",
                  "input": { "coordinate": [100, 200] } },
                { "type": "tool_use", "id": "toolu_2", "name": "screenshot", "toolset_name": "computer",
                  "input": {} }
            ]),
            "tool_use",
        );
        let second = message(
            json!([
                { "type": "tool_use", "id": "toolu_3", "name": "need_human",
                  "input": { "kind": "secret", "reason": "Kolom kata sandi", "area": [1, 2, 3, 4] } }
            ]),
            "tool_use",
        );
        let server = MockServer::start(vec![first, second]).await;
        let pilot = ClaudePilot::new("kunci-uji".into(), "model-uji", Some(&server.url)).unwrap();
        let mut session = pilot.start_step(&context());

        let turn = session.turn(&[], None, Some(&capture())).await.unwrap();
        assert_eq!(
            turn.usage,
            Usage {
                input_tokens: 1500,
                output_tokens: 80
            }
        );
        assert_eq!(turn.calls.len(), 2);
        assert_eq!(
            turn.calls[1].kind,
            CallKind::Actions(vec![Action::Screenshot])
        );

        let results = [CallResult::ok("toolu_1"), CallResult::ok("toolu_2")];
        let turn = session
            .turn(&results, None, Some(&capture()))
            .await
            .unwrap();
        assert_eq!(
            turn.calls[0].kind,
            CallKind::Help {
                kind: HelpKind::Secret,
                reason: "Kolom kata sandi".into(),
                area: Some([1, 2, 3, 4])
            }
        );

        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].path, "/v1/messages");
        // SDK versi ini mengirim kunci API sebagai `authorization: Bearer`.
        assert_eq!(
            requests[0].header("authorization").as_deref(),
            Some("Bearer kunci-uji")
        );

        let body = &requests[0].body;
        assert_eq!(body["model"], "model-uji");
        assert_eq!(body["tools"][0]["type"], "computer_toolset_20260801");
        assert_eq!(body["tools"][0]["configs"]["zoom"]["enabled"], false);
        assert_eq!(body["tools"][1]["name"], "step_done");
        assert_eq!(body["tools"][2]["name"], "need_human");
        let opening = &body["messages"][0]["content"];
        assert!(opening[0]["text"]
            .as_str()
            .unwrap()
            .contains("Open Notepad"));
        assert_eq!(opening[1]["source"]["data"], "QUJD");

        let body = &requests[1].body;
        // Balasan AI dikirim ulang tanpa blok teks kosong.
        assert_eq!(body["messages"][1]["content"].as_array().unwrap().len(), 2);
        let results = &body["messages"][2]["content"];
        assert_eq!(results[0]["type"], "tool_result");
        assert_eq!(results[0]["tool_use_id"], "toolu_1");
        assert_eq!(results[0]["toolset_name"], "computer");
        // Hasil `screenshot` membawa gambar, jadi tidak ada gambar kedua di ujung.
        assert_eq!(results[1]["content"][1]["type"], "image");
        assert_eq!(results.as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn failed_and_skipped_actions_are_reported_as_errors() {
        let first = message(
            json!([
                { "type": "tool_use", "id": "toolu_1", "name": "key", "toolset_name": "computer",
                  "input": { "text": "ctrl+nope" } },
                { "type": "tool_use", "id": "toolu_2", "name": "type", "toolset_name": "computer",
                  "input": { "text": "x" } }
            ]),
            "tool_use",
        );
        let second = message(json!([{ "type": "text", "text": "Selesai." }]), "end_turn");
        let server = MockServer::start(vec![first, second]).await;
        let pilot = ClaudePilot::new("kunci-uji".into(), "model-uji", Some(&server.url)).unwrap();
        let mut session = pilot.start_step(&context());

        let turn = session.turn(&[], None, Some(&capture())).await.unwrap();
        assert!(matches!(turn.calls[0].kind, CallKind::Unsupported(_)));

        let results = [
            CallResult::error("toolu_1", "unknown key: nope"),
            CallResult::skipped("toolu_2"),
        ];
        let turn = session
            .turn(&results, None, Some(&capture()))
            .await
            .unwrap();
        assert!(turn.calls.is_empty());

        let sent = &server.requests()[1].body["messages"][2]["content"];
        assert_eq!(sent[0]["is_error"], true);
        assert_eq!(sent[1]["is_error"], true);
        assert_eq!(sent[1]["content"][0]["text"], SKIPPED_TEXT);
        // Screenshot terbaru tetap ikut, sebagai blok gambar tersendiri.
        assert_eq!(sent[2]["type"], "image");
    }

    #[tokio::test]
    async fn refusal_and_auth_errors_are_mapped() {
        let server = MockServer::start(vec![message(json!([]), "refusal")]).await;
        let pilot = ClaudePilot::new("kunci-uji".into(), "model-uji", Some(&server.url)).unwrap();
        let mut session = pilot.start_step(&context());
        assert_eq!(
            session.turn(&[], None, Some(&capture())).await.unwrap_err(),
            AppError::new(ErrorCode::PilotRefused)
        );

        let error =
            json!({ "type": "error", "error": { "type": "authentication_error", "message": "x" } });
        let server = MockServer::start_with_status(401, vec![error.to_string()]).await;
        let pilot = ClaudePilot::new("kunci-salah".into(), "model-uji", Some(&server.url)).unwrap();
        let input = PlanInput::Topic {
            topic: "Notepad".into(),
        };
        assert_eq!(
            pilot.make_plan(&input, Language::Id).await.unwrap_err(),
            AppError::new(ErrorCode::Unauthorized)
        );
    }

    #[tokio::test]
    async fn make_plan_asks_for_structured_output() {
        let plan = json!({ "steps": [{ "title": "Buka", "instruction": "Open Notepad", "narration": "Buka Notepad.",
            "onScreenText": "", "secret": false }] });
        let reply = message(
            json!([{ "type": "text", "text": plan.to_string() }]),
            "end_turn",
        );
        let server = MockServer::start(vec![reply]).await;
        let pilot = ClaudePilot::new("kunci-uji".into(), "model-uji", Some(&server.url)).unwrap();
        let input = PlanInput::Topic {
            topic: "Cara pakai Notepad".into(),
        };
        let (plan, usage) = pilot.make_plan(&input, Language::Id).await.unwrap();
        assert_eq!(plan.steps[0].instruction, "Open Notepad");
        assert_eq!(usage.output_tokens, 80);

        let body = &server.requests()[0].body;
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert!(body["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("Cara pakai Notepad"));
        assert!(body["system"].as_str().unwrap().contains("in Indonesian"));
    }
}
