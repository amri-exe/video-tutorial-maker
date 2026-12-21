//! ElevenLabs text-to-speech.
//! Dokumen: https://elevenlabs.io/docs/api-reference/text-to-speech/convert

use std::time::Duration;

use async_trait::async_trait;
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::settings::ElevenLabsSettings;

use super::voice::VoiceProvider;
use super::{ensure_success, http_client, require_url_safe};

const BASE_URL: &str = "https://api.elevenlabs.io";
const KEY_HEADER: &str = "xi-api-key";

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
            .query(&[("output_format", "mp3_44100_128")])
            .header(KEY_HEADER, &self.api_key)
            .json(&self.speech_body(text))
            .send()
            .await?;
        Ok(ensure_success(response)?.bytes().await?.to_vec())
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
}
