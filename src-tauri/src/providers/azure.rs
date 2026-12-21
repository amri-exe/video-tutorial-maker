//! Azure Speech text-to-speech.
//! Dokumen: https://learn.microsoft.com/azure/ai-services/speech-service/rest-text-to-speech

use std::time::Duration;

use async_trait::async_trait;
use serde::Deserialize;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::settings::AzureSettings;

use super::voice::VoiceProvider;
use super::{ensure_success, http_client, require_url_safe};

const KEY_HEADER: &str = "Ocp-Apim-Subscription-Key";
const OUTPUT_FORMAT: &str = "audio-24khz-96kbitrate-mono-mp3";

#[derive(Debug)]
pub struct AzureVoice {
    api_key: String,
    region: String,
    voice_name: String,
}

#[derive(Deserialize)]
struct VoiceEntry {
    #[serde(rename = "ShortName")]
    short_name: String,
}

impl AzureVoice {
    pub fn new(settings: &AzureSettings, api_key: String) -> AppResult<Self> {
        // Region menjadi nama host, jadi hanya huruf kecil dan angka.
        require_url_safe("region", &settings.region, &[])?;
        if settings.region.chars().any(|c| c.is_ascii_uppercase()) {
            return Err(AppError::invalid_field("region"));
        }
        if settings.voice_name.is_empty() {
            return Err(AppError::missing_field("voiceName"));
        }
        Ok(Self {
            api_key,
            region: settings.region.clone(),
            voice_name: settings.voice_name.clone(),
        })
    }

    fn host(&self) -> String {
        format!("https://{}.tts.speech.microsoft.com", self.region)
    }

    fn voices_url(&self) -> String {
        format!("{}/cognitiveservices/voices/list", self.host())
    }

    fn speech_url(&self) -> String {
        format!("{}/cognitiveservices/v1", self.host())
    }

    /// Bahasa diambil dari awalan nama suara, mis. `xx-YY` dari `xx-YY-NamaNeural`.
    fn locale(&self) -> String {
        self.voice_name
            .split('-')
            .take(2)
            .collect::<Vec<_>>()
            .join("-")
    }

    fn ssml(&self, text: &str) -> String {
        format!(
            "<speak version='1.0' xml:lang='{lang}'><voice name='{name}'>{text}</voice></speak>",
            lang = xml_escape(&self.locale()),
            name = xml_escape(&self.voice_name),
            text = xml_escape(text),
        )
    }
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

#[async_trait]
impl VoiceProvider for AzureVoice {
    async fn test_connection(&self) -> AppResult<()> {
        let response = http_client(Duration::from_secs(30))?
            .get(self.voices_url())
            .header(KEY_HEADER, &self.api_key)
            .send()
            .await?;
        let voices: Vec<VoiceEntry> = ensure_success(response)?.json().await?;
        if voices.iter().any(|v| v.short_name == self.voice_name) {
            Ok(())
        } else {
            Err(AppError::new(ErrorCode::NotFound))
        }
    }

    async fn synthesize(&self, text: &str) -> AppResult<Vec<u8>> {
        let response = http_client(Duration::from_secs(120))?
            .post(self.speech_url())
            .header(KEY_HEADER, &self.api_key)
            .header("Content-Type", "application/ssml+xml")
            .header("X-Microsoft-OutputFormat", OUTPUT_FORMAT)
            .body(self.ssml(text))
            .send()
            .await?;
        Ok(ensure_success(response)?.bytes().await?.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> AzureSettings {
        AzureSettings {
            region: "wilayahuji".into(),
            voice_name: "xx-YY-UjiNeural".into(),
        }
    }

    #[test]
    fn every_field_is_required() {
        let mut settings = filled();
        settings.region.clear();
        assert_eq!(
            AzureVoice::new(&settings, "k".into()).unwrap_err(),
            AppError::missing_field("region")
        );
        let mut settings = filled();
        settings.voice_name.clear();
        assert_eq!(
            AzureVoice::new(&settings, "k".into()).unwrap_err(),
            AppError::missing_field("voiceName")
        );
    }

    #[test]
    fn region_cannot_change_the_host() {
        for bad in ["evil.example/x", "a.b", "user@host", "Wilayah", "a-b"] {
            let mut settings = filled();
            settings.region = bad.into();
            assert_eq!(
                AzureVoice::new(&settings, "k".into()).unwrap_err(),
                AppError::invalid_field("region"),
                "{bad}"
            );
        }
    }

    #[test]
    fn builds_urls_and_escaped_ssml() {
        let voice = AzureVoice::new(&filled(), "k".into()).unwrap();
        assert_eq!(
            voice.speech_url(),
            "https://wilayahuji.tts.speech.microsoft.com/cognitiveservices/v1"
        );
        assert_eq!(
            voice.ssml("A < B & \"C\""),
            "<speak version='1.0' xml:lang='xx-YY'><voice name='xx-YY-UjiNeural'>\
             A &lt; B &amp; &quot;C&quot;</voice></speak>"
        );
    }
}
