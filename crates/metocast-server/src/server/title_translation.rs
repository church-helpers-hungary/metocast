//! `POST /api/events/translate-title`: an English title for a Hungarian sermon title, from the
//! `openai` connector's key. It only answers; the editor puts the result in `titleEn`, where the
//! operator can change it before saving.

use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use metocast_core::connectors::ConnectorConfig as _;
use metocast_core::events::{TranslateTitle, TranslatedTitle};
use metocast_core::transcription::{OPENAI_CONFIG_KEY, OpenAiConfig};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::database::settings;
use crate::server::AppState;
use crate::transcription::library::{CHAT_URL, CLEANUP_MODEL};

const PROMPT: &str = "You translate the title of a Hungarian Reformed church service or sermon \
into English for YouTube. Answer with a short, natural English title in the same tone. Keep \
people's and places' names as they are, and do not add dates, Bible references or quotation \
marks. Answer with JSON: `title`.";

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

pub async fn translate_title_route(
    State(state): State<AppState>,
    Json(body): Json<TranslateTitle>,
) -> Response {
    let title = body.title.trim();
    if title.is_empty() {
        return error(StatusCode::BAD_REQUEST, "title_empty");
    }
    let config: OpenAiConfig = settings::get_json(&state.pool, OPENAI_CONFIG_KEY).await;
    if !config.is_configured() {
        return error(StatusCode::BAD_REQUEST, "transcription_not_configured");
    }
    match translate(&reqwest::Client::new(), CHAT_URL, &config.api_key, title).await {
        Ok(title_en) => Json(TranslatedTitle { title_en }).into_response(),
        Err(message) => {
            tracing::warn!("translate title: {message}");
            error(StatusCode::BAD_GATEWAY, &message)
        }
    }
}

async fn translate(
    http: &reqwest::Client,
    url: &str,
    api_key: &str,
    title: &str,
) -> Result<String, String> {
    let body = json!({
        "model": CLEANUP_MODEL,
        "reasoning_effort": "low",
        "messages": [
            { "role": "system", "content": PROMPT },
            { "role": "user", "content": title },
        ],
        "response_format": {
            "type": "json_schema",
            "json_schema": {
                "name": "english_title",
                "strict": true,
                "schema": {
                    "type": "object",
                    "properties": { "title": { "type": "string" } },
                    "required": ["title"],
                    "additionalProperties": false,
                },
            },
        },
    });
    let response = http
        .post(url)
        .bearer_auth(api_key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("OpenAI request failed: {}", e.without_url()))?;
    let status = response.status();
    let answer: Value = response
        .json()
        .await
        .map_err(|e| format!("OpenAI response unreadable: {}", e.without_url()))?;
    if !status.is_success() {
        let message = answer["error"]["message"].as_str().unwrap_or_default();
        return Err(format!("OpenAI {status}: {message}"));
    }
    let content = answer["choices"][0]["message"]["content"]
        .as_str()
        .ok_or("the model sent no text")?;
    #[derive(Deserialize)]
    struct Answer {
        title: String,
    }
    let translated = serde_json::from_str::<Answer>(content)
        .map_err(|e| format!("the model's answer is not the expected JSON: {e}"))?
        .title;
    let translated = translated.trim();
    if translated.is_empty() {
        return Err("the model sent an empty title".to_string());
    }
    Ok(translated.to_string())
}
