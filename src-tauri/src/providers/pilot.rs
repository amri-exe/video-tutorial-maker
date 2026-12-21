//! Cek koneksi untuk otak Mode Otomatis: Claude API dan OpenAI API.
//! Keduanya mengambil satu model berdasarkan ID, jadi kunci API dan Model ID
//! teruji sekaligus tanpa biaya token.

use std::time::Duration;

use anthropic::{ApiErrorKind, CallError};

use crate::error::{AppError, AppResult, ErrorCode};

use super::{ensure_success, http_client, require_url_safe};

const OPENAI_BASE_URL: &str = "https://api.openai.com";
const MODEL_ID_EXTRA: [char; 4] = ['-', '.', '_', ':'];

fn check_model_id(model_id: &str) -> AppResult<()> {
    require_url_safe("modelId", model_id, &MODEL_ID_EXTRA)
}

pub async fn test_claude(api_key: String, model_id: &str) -> AppResult<()> {
    check_model_id(model_id)?;
    let client = anthropic::Client::new(api_key).map_err(|_| AppError::invalid_field("apiKey"))?;
    match client.models().retrieve(model_id).await {
        Ok(_) => Ok(()),
        Err(CallError::Api(error)) => Err(match error.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => {
                AppError::new(ErrorCode::Unauthorized)
            }
            ApiErrorKind::NotFound => AppError::new(ErrorCode::NotFound),
            ApiErrorKind::RateLimit => AppError::new(ErrorCode::RateLimited),
            _ => AppError::from_status(error.status().as_u16()),
        }),
        Err(_) => Err(AppError::new(ErrorCode::Network)),
    }
}

fn openai_model_url(model_id: &str) -> String {
    format!("{OPENAI_BASE_URL}/v1/models/{model_id}")
}

pub async fn test_openai(api_key: &str, model_id: &str) -> AppResult<()> {
    check_model_id(model_id)?;
    let response = http_client(Duration::from_secs(30))?
        .get(openai_model_url(model_id))
        .bearer_auth(api_key)
        .send()
        .await?;
    ensure_success(response).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_id_is_required_and_url_safe() {
        assert_eq!(
            check_model_id("").unwrap_err(),
            AppError::missing_field("modelId")
        );
        assert_eq!(
            check_model_id("../files").unwrap_err(),
            AppError::invalid_field("modelId")
        );
        assert!(check_model_id("model-uji_1.5:abc").is_ok());
        assert_eq!(
            openai_model_url("model-uji"),
            "https://api.openai.com/v1/models/model-uji"
        );
    }
}
