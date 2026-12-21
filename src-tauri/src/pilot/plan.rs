//! Rencana Mode Otomatis: daftar langkah yang disusun AI, lalu diedit dan
//! disetujui pengguna sebelum dijalankan.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult, ErrorCode};

pub const TOPIC_MAX_CHARS: usize = 500;
pub const STEP_TEXT_MAX_CHARS: usize = 2_000;
/// Batas keras jumlah langkah, di luar batas yang diisi pengguna di Pengaturan.
pub const STEPS_HARD_MAX: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlanStep {
    pub title: String,
    /// Apa yang harus dikerjakan pilot di layar.
    pub instruction: String,
    /// Naskah narasi untuk langkah ini.
    pub narration: String,
    /// Teks pendek yang tampil di video. Boleh kosong.
    pub on_screen_text: String,
    /// Langkah berisi isian rahasia (kata sandi, OTP). Pilot berhenti dan
    /// pengguna mengisi sendiri. Layar tidak dikirim ke AI selama itu.
    pub secret: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Plan {
    pub steps: Vec<PlanStep>,
}

/// Dua cara masuk: topik saja, atau langkah yang ditulis pengguna.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "camelCase")]
pub enum PlanInput {
    Topic { topic: String },
    Steps { steps: Vec<String> },
}

fn plan_error(detail: &str) -> AppError {
    AppError::with_detail(ErrorCode::PilotPlan, detail)
}

impl PlanInput {
    pub fn normalized(self) -> AppResult<Self> {
        match self {
            PlanInput::Topic { topic } => {
                let topic = topic.trim().to_string();
                if topic.is_empty() {
                    return Err(plan_error("empty"));
                }
                if topic.chars().count() > TOPIC_MAX_CHARS {
                    return Err(plan_error("too_long"));
                }
                Ok(PlanInput::Topic { topic })
            }
            PlanInput::Steps { steps } => {
                let steps: Vec<String> = steps
                    .into_iter()
                    .map(|step| step.trim().to_string())
                    .filter(|step| !step.is_empty())
                    .collect();
                if steps.is_empty() {
                    return Err(plan_error("empty"));
                }
                if steps.len() > STEPS_HARD_MAX {
                    return Err(plan_error("too_many_steps"));
                }
                if steps
                    .iter()
                    .any(|step| step.chars().count() > STEP_TEXT_MAX_CHARS)
                {
                    return Err(plan_error("too_long"));
                }
                Ok(PlanInput::Steps { steps })
            }
        }
    }
}

impl Plan {
    /// Merapikan dan memeriksa rencana sebelum dijalankan. `max_steps` adalah
    /// batas langkah dari Pengaturan.
    pub fn normalized(mut self, max_steps: u32) -> AppResult<Self> {
        for step in &mut self.steps {
            for text in [
                &mut step.title,
                &mut step.instruction,
                &mut step.narration,
                &mut step.on_screen_text,
            ] {
                *text = text.trim().to_string();
                if text.chars().count() > STEP_TEXT_MAX_CHARS {
                    return Err(plan_error("too_long"));
                }
            }
        }
        // Langkah rahasia boleh tanpa instruksi: pilot memang tidak mengerjakannya.
        self.steps
            .retain(|step| !(step.title.is_empty() && step.instruction.is_empty()));
        if self.steps.is_empty() {
            return Err(plan_error("empty"));
        }
        if self
            .steps
            .iter()
            .any(|step| !step.secret && step.instruction.is_empty())
        {
            return Err(plan_error("empty"));
        }
        if self.steps.len() > STEPS_HARD_MAX || self.steps.len() > max_steps as usize {
            return Err(plan_error("too_many_steps"));
        }
        Ok(self)
    }
}

/// Skema JSON balasan rencana. Dipakai untuk keluaran terstruktur dua penyedia.
pub fn plan_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "steps": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "instruction": { "type": "string" },
                        "narration": { "type": "string" },
                        "onScreenText": { "type": "string" },
                        "secret": { "type": "boolean" }
                    },
                    "required": ["title", "instruction", "narration", "onScreenText", "secret"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["steps"],
        "additionalProperties": false
    })
}

/// Membaca rencana dari teks JSON balasan AI.
pub fn parse_plan(text: &str) -> AppResult<Plan> {
    let plan: Plan = serde_json::from_str(text.trim())
        .map_err(|_| AppError::with_detail(ErrorCode::PilotBadReply, "plan"))?;
    if plan.steps.is_empty() {
        return Err(AppError::with_detail(ErrorCode::PilotBadReply, "plan"));
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(title: &str, instruction: &str) -> PlanStep {
        PlanStep {
            title: title.into(),
            instruction: instruction.into(),
            ..PlanStep::default()
        }
    }

    #[test]
    fn input_is_trimmed_and_checked() {
        assert_eq!(
            PlanInput::Topic {
                topic: "  Cara pakai Notepad ".into()
            }
            .normalized()
            .unwrap(),
            PlanInput::Topic {
                topic: "Cara pakai Notepad".into()
            }
        );
        assert_eq!(
            PlanInput::Topic { topic: " ".into() }
                .normalized()
                .unwrap_err(),
            plan_error("empty")
        );
        assert_eq!(
            PlanInput::Topic {
                topic: "x".repeat(TOPIC_MAX_CHARS + 1)
            }
            .normalized()
            .unwrap_err(),
            plan_error("too_long")
        );
        assert_eq!(
            PlanInput::Steps {
                steps: vec![" a ".into(), "".into(), "b".into()]
            }
            .normalized()
            .unwrap(),
            PlanInput::Steps {
                steps: vec!["a".into(), "b".into()]
            }
        );
        assert_eq!(
            PlanInput::Steps {
                steps: vec!["  ".into()]
            }
            .normalized()
            .unwrap_err(),
            plan_error("empty")
        );
    }

    #[test]
    fn plan_respects_the_step_limit() {
        let plan = Plan {
            steps: vec![step("a", "x"), step("b", "y"), step("c", "z")],
        };
        assert_eq!(plan.clone().normalized(3).unwrap().steps.len(), 3);
        assert_eq!(
            plan.normalized(2).unwrap_err(),
            plan_error("too_many_steps")
        );
    }

    #[test]
    fn plan_drops_blank_steps_and_needs_instructions() {
        let plan = Plan {
            steps: vec![step(" ", " "), step("Buka", " klik Start ")],
        };
        let plan = plan.normalized(10).unwrap();
        assert_eq!(plan.steps, vec![step("Buka", "klik Start")]);

        let missing = Plan {
            steps: vec![step("Judul saja", "")],
        };
        assert_eq!(missing.normalized(10).unwrap_err(), plan_error("empty"));

        let secret = Plan {
            steps: vec![PlanStep {
                title: "Isi kata sandi".into(),
                secret: true,
                ..PlanStep::default()
            }],
        };
        assert!(secret.normalized(10).is_ok());
        assert_eq!(
            Plan::default().normalized(10).unwrap_err(),
            plan_error("empty")
        );
    }

    #[test]
    fn parses_the_ai_reply() {
        let text = r#"{"steps":[{"title":"Buka Notepad","instruction":"Klik Start","narration":"Pertama, buka Notepad.","onScreenText":"Buka Notepad","secret":false}]}"#;
        let plan = parse_plan(text).unwrap();
        assert_eq!(plan.steps[0].on_screen_text, "Buka Notepad");
        assert!(!plan.steps[0].secret);
        assert!(parse_plan("bukan json").is_err());
        assert!(parse_plan(r#"{"steps":[]}"#).is_err());
    }

    #[test]
    fn schema_lists_every_step_field() {
        let schema = plan_schema();
        let required = &schema["properties"]["steps"]["items"]["required"];
        let sample = serde_json::to_value(PlanStep::default()).unwrap();
        for key in sample.as_object().unwrap().keys() {
            assert!(
                required.as_array().unwrap().iter().any(|name| name == key),
                "{key}"
            );
        }
    }
}
