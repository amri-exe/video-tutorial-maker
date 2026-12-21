//! ElevenLabs text-to-speech.
//! Dokumen: https://elevenlabs.io/docs/api-reference/text-to-speech/convert
//! dan .../text-to-speech/convert-with-timestamps (narasi per langkah).

use std::time::Duration;

use async_trait::async_trait;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::settings::ElevenLabsSettings;

use super::voice::{Alignment, Speech, SpeechContext, VoiceProvider};
use super::{ensure_success, http_client, require_url_safe};

const BASE_URL: &str = "https://api.elevenlabs.io";
const KEY_HEADER: &str = "xi-api-key";
const OUTPUT_FORMAT: &str = "mp3_44100_128";

#[derive(Deserialize)]
struct TimedResponse {
    audio_base64: String,
    alignment: Option<TimedAlignment>,
}

#[derive(Deserialize)]
struct TimedAlignment {
    characters: Vec<String>,
    character_start_times_seconds: Vec<f64>,
    character_end_times_seconds: Vec<f64>,
}

/// Mengurai balasan `with-timestamps`. Balasan yang tidak bisa dibaca
/// dilaporkan sebagai galat layanan, tanpa menyertakan isinya.
fn parse_timed(body: &[u8]) -> AppResult<Speech> {
    let bad = || AppError::with_detail(ErrorCode::Http, "200");
    let parsed: TimedResponse = serde_json::from_slice(body).map_err(|_| bad())?;
    let audio = base64::engine::general_purpose::STANDARD
        .decode(parsed.audio_base64)
        .map_err(|_| bad())?;
    if audio.is_empty() {
        return Err(bad());
    }
    let alignment = parsed.alignment.and_then(|a| {
        Alignment {
            characters: a.characters,
            starts: a.character_start_times_seconds,
            ends: a.character_end_times_seconds,
        }
        .checked()
    });
    Ok(Speech { audio, alignment })
}

#[derive(Debug)]
pub struct ElevenLabsVoice {
    api_key: String,
    voice_id: String,
    model_id: String,
    stability: f64,
    similarity: f64,
}

impl ElevenLabsVoice {
    pub fn new(settings: &ElevenLabsSettings, api_key: String) -> AppResult<Self> {
        require_url_safe("voiceId", &settings.voice_id, &[])?;
        if settings.model_id.is_empty() {
            return Err(AppError::missing_field("modelId"));
        }
        Ok(Self {
            api_key,
            voice_id: settings.voice_id.clone(),
            model_id: settings.model_id.clone(),
            stability: settings
                .stability
                .ok_or_else(|| AppError::missing_field("stability"))?,
            similarity: settings
                .similarity
                .ok_or_else(|| AppError::missing_field("similarity"))?,
        })
    }

    fn voice_url(&self) -> String {
        format!("{BASE_URL}/v1/voices/{}", self.voice_id)
    }

    fn speech_url(&self) -> String {
        format!("{BASE_URL}/v1/text-to-speech/{}", self.voice_id)
    }

    fn timed_speech_url(&self) -> String {
        format!("{}/with-timestamps", self.speech_url())
    }

    /// Badan permintaan narasi: sama dengan `speech_body`, ditambah naskah
    /// tetangga bila ada.
    fn narration_body(&self, text: &str, context: &SpeechContext) -> Value {
        let mut body = self.speech_body(text);
        for (key, value) in [
            ("previous_text", &context.previous_text),
            ("next_text", &context.next_text),
        ] {
            if let Some(value) = value.as_deref().filter(|v| !v.trim().is_empty()) {
                body[key] = json!(value);
            }
        }
        body
    }

    fn speech_body(&self, text: &str) -> Value {
        json!({
            "text": text,
            "model_id": self.model_id,
            "voice_settings": {
                "stability": self.stability,
                "similarity_boost": self.similarity,
            },
        })
    }
}

#[async_trait]
impl VoiceProvider for ElevenLabsVoice {
    async fn test_connection(&self) -> AppResult<()> {
        let response = http_client(Duration::from_secs(30))?
            .get(self.voice_url())
            .header(KEY_HEADER, &self.api_key)
            .send()
            .await?;
        ensure_success(response).map(|_| ())
    }

    async fn synthesize(&self, text: &str) -> AppResult<Vec<u8>> {
        let response = http_client(Duration::from_secs(120))?
            .post(self.speech_url())
            .query(&[("output_format", OUTPUT_FORMAT)])
            .header(KEY_HEADER, &self.api_key)
            .json(&self.speech_body(text))
            .send()
            .await?;
        Ok(ensure_success(response)?.bytes().await?.to_vec())
    }

    async fn narrate(&self, text: &str, context: &SpeechContext) -> AppResult<Speech> {
        let response = http_client(Duration::from_secs(180))?
            .post(self.timed_speech_url())
            .query(&[("output_format", OUTPUT_FORMAT)])
            .header(KEY_HEADER, &self.api_key)
            .json(&self.narration_body(text, context))
            .send()
            .await?;
        parse_timed(&ensure_success(response)?.bytes().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> ElevenLabsSettings {
        ElevenLabsSettings {
            voice_id: "SuaraUji123".into(),
            model_id: "model-uji".into(),
            stability: Some(0.4),
            similarity: Some(0.8),
        }
    }

    #[test]
    fn every_field_is_required() {
        type Clear = fn(&mut ElevenLabsSettings);
        let cases: [(&str, Clear); 4] = [
            ("voiceId", |s| s.voice_id.clear()),
            ("modelId", |s| s.model_id.clear()),
            ("stability", |s| s.stability = None),
            ("similarity", |s| s.similarity = None),
        ];
        for (field, clear) in cases {
            let mut settings = filled();
            clear(&mut settings);
            assert_eq!(
                ElevenLabsVoice::new(&settings, "k".into()).unwrap_err(),
                AppError::missing_field(field)
            );
        }
    }

    #[test]
    fn voice_id_cannot_change_the_address() {
        let mut settings = filled();
        settings.voice_id = "../user".into();
        assert_eq!(
            ElevenLabsVoice::new(&settings, "k".into()).unwrap_err(),
            AppError::invalid_field("voiceId")
        );
    }

    #[test]
    fn builds_request_from_settings_only() {
        let voice = ElevenLabsVoice::new(&filled(), "k".into()).unwrap();
        assert_eq!(
            voice.speech_url(),
            "https://api.elevenlabs.io/v1/text-to-speech/SuaraUji123"
        );
        assert_eq!(
            voice.speech_body("Halo"),
            json!({
                "text": "Halo",
                "model_id": "model-uji",
                "voice_settings": { "stability": 0.4, "similarity_boost": 0.8 },
            })
        );
    }

    #[test]
    fn narration_adds_neighbour_text_only_when_present() {
        let voice = ElevenLabsVoice::new(&filled(), "k".into()).unwrap();
        assert_eq!(
            voice.timed_speech_url(),
            "https://api.elevenlabs.io/v1/text-to-speech/SuaraUji123/with-timestamps"
        );
        assert_eq!(
            voice.narration_body("Halo", &SpeechContext::default()),
            voice.speech_body("Halo")
        );
        let context = SpeechContext {
            previous_text: Some("Sebelum.".into()),
            next_text: Some("  ".into()),
        };
        let body = voice.narration_body("Halo", &context);
        assert_eq!(body["previous_text"], "Sebelum.");
        assert!(body.get("next_text").is_none());
    }

    #[test]
    fn parses_timed_response() {
        let body = json!({
            "audio_base64": "QUJD",
            "alignment": {
                "characters": ["H", "i"],
                "character_start_times_seconds": [0.0, 0.1],
                "character_end_times_seconds": [0.1, 0.3],
            },
        });
        let speech = parse_timed(body.to_string().as_bytes()).unwrap();
        assert_eq!(speech.audio, b"ABC");
        assert_eq!(speech.alignment.unwrap().duration_ms(), Some(300));

        // Tanpa waktu per huruf tetap sah; audio kosong atau rusak tidak.
        let speech = parse_timed(br#"{"audio_base64":"QUJD","alignment":null}"#).unwrap();
        assert!(speech.alignment.is_none());
        for bad in [
            &br#"{"audio_base64":""}"#[..],
            b"{}",
            b"bukan json",
            br#"{"audio_base64":"***"}"#,
        ] {
            assert_eq!(parse_timed(bad).unwrap_err().code, ErrorCode::Http);
        }
    }
}
