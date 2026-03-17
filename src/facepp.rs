use anyhow::{Result, anyhow};
use axum::Json;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use reqwest::Client;
use reqwest::multipart::{Form, Part};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use url::Url;

const FACEPP_DETECT_URL: &str = "https://api-us.faceplusplus.com/facepp/v3/detect";
const FACEPP_RETURN_ATTRIBUTES: &str =
    "gender,age,smiling,headpose,facequality,blur,eyestatus,emotion,ethnicity,beauty,mouthstatus,eyegaze,skinstatus";
const HTTP_TIMEOUT: Duration = Duration::from_secs(30);
const FACEPP_CONCURRENCY_LIMIT: &str = "CONCURRENCY_LIMIT_EXCEEDED";

const FACEPP_CREDENTIALS: [(&str, &str); 5] = [
    (
        "wYnMGKctNr3qgRCqk5R3dNwFnOo1yPdK",
        "5AU5Wi4-PhuVUdVxvntc4O4BWL2qkFcS",
    ),
    (
        "iAqFSWu6C6gW2P0Gqdua-llKmxIU8mFG",
        "5anzU7n0kJlq3P9lVbxSPwXVwYpJaxvg",
    ),
    (
        "WTbC5_yFVCaaQxZYvLzOsYYyhvgmBdq1",
        "o4EPQGwCZETe_cb_WW3cnyyuLhvPPq2k",
    ),
    (
        "kMuByppiL9mmauVD81tSj7Dg6z4ggsOs",
        "QUJFkhvibzcNfKpnNXQLCli1pwH7xzdo",
    ),
    (
        "mfMe3IharRMf3U5N3rXy_6xP5aSNQY_4",
        "9kSWQXKnLzAiABM2I9MFBMKlYsrYifIL",
    ),
];

static FACEPP_CREDENTIAL_INDEX: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Deserialize)]
pub(crate) struct FaceppDetectRequest {
    image_url: String,
}

#[derive(Debug, Serialize)]
struct FaceppDetectResponse {
    ok: bool,
    image_url: String,
    face_found: bool,
    face_count: usize,
    primary_face: Option<Value>,
    payload: Value,
}

enum DetectAttemptError {
    ConcurrencyLimited(anyhow::Error),
    Other(anyhow::Error),
}

fn truncate_preview(value: &str) -> String {
    const MAX: usize = 500;
    if value.chars().count() <= MAX {
        return value.to_string();
    }
    value.chars().take(MAX).collect::<String>() + "..."
}

fn next_credential_start_index() -> usize {
    FACEPP_CREDENTIAL_INDEX.fetch_add(1, Ordering::Relaxed) % FACEPP_CREDENTIALS.len()
}

fn is_concurrency_limit_error(payload: &Value) -> bool {
    payload
        .get("error_message")
        .and_then(|v| v.as_str())
        .map(|msg| msg.contains(FACEPP_CONCURRENCY_LIMIT))
        .unwrap_or(false)
}

fn build_image_part(image_bytes: &[u8], content_type: Option<&str>) -> Part {
    if let Some(content_type) = content_type {
        match Part::bytes(image_bytes.to_vec())
            .file_name("avatar.jpg")
            .mime_str(content_type)
        {
            Ok(part) => return part,
            Err(_) => {}
        }
    }

    Part::bytes(image_bytes.to_vec()).file_name("avatar.jpg")
}

fn validate_image_url(image_url: &str) -> Result<&str> {
    let url = image_url.trim();
    if url.is_empty() {
        return Err(anyhow!("image_url is required"));
    }

    let parsed = Url::parse(url).map_err(|err| anyhow!("invalid image_url: {}", err))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(anyhow!("image_url must use http or https"));
    }

    Ok(url)
}

async fn download_image(client: &Client, image_url: &str) -> Result<(Vec<u8>, Option<String>)> {
    let resp = client.get(image_url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(
            "failed to download image: status={}, body={}",
            status,
            truncate_preview(&body)
        ));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_string());
    let bytes = resp.bytes().await?;
    if bytes.is_empty() {
        return Err(anyhow!("downloaded image is empty"));
    }

    Ok((bytes.to_vec(), content_type))
}

async fn detect_with_credential(
    client: &Client,
    image_url: &str,
    image_bytes: &[u8],
    content_type: Option<&str>,
    credential: (&str, &str),
) -> std::result::Result<FaceppDetectResponse, DetectAttemptError> {
    let image_part = build_image_part(image_bytes, content_type);
    let form = Form::new()
        .text("api_key", credential.0.to_string())
        .text("api_secret", credential.1.to_string())
        .text(
            "return_attributes",
            FACEPP_RETURN_ATTRIBUTES.to_string(),
        )
        .part("image_file", image_part);

    let resp = client
        .post(FACEPP_DETECT_URL)
        .multipart(form)
        .send()
        .await
        .map_err(|err| DetectAttemptError::Other(anyhow!(err)))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let payload: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));

    if !status.is_success() {
        let error = anyhow!(
            "face++ detect request failed: status={}, body={}",
            status,
            truncate_preview(&body)
        );
        return if is_concurrency_limit_error(&payload) {
            Err(DetectAttemptError::ConcurrencyLimited(error))
        } else {
            Err(DetectAttemptError::Other(error))
        };
    }

    let payload: Value = serde_json::from_str(&body).map_err(|err| {
        DetectAttemptError::Other(anyhow!(
            "failed to parse face++ response: {}, body={}",
            err,
            truncate_preview(&body)
        ))
    })?;

    if let Some(error_message) = payload.get("error_message").and_then(|v| v.as_str()) {
        let error = anyhow!("face++ returned error: {}", error_message);
        return if error_message.contains(FACEPP_CONCURRENCY_LIMIT) {
            Err(DetectAttemptError::ConcurrencyLimited(error))
        } else {
            Err(DetectAttemptError::Other(error))
        };
    }

    let faces = payload
        .get("faces")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let primary_face = faces.first().cloned();
    let face_count = faces.len();

    Ok(FaceppDetectResponse {
        ok: true,
        image_url: image_url.to_string(),
        face_found: face_count > 0,
        face_count,
        primary_face,
        payload,
    })
}

async fn detect_face(image_url: &str) -> Result<FaceppDetectResponse> {
    let image_url = validate_image_url(image_url)?;
    let client = Client::builder().timeout(HTTP_TIMEOUT).build()?;
    let (image_bytes, content_type) = download_image(&client, image_url).await?;

    let start_idx = next_credential_start_index();
    let mut last_error = None;

    for offset in 0..FACEPP_CREDENTIALS.len() {
        let credential = FACEPP_CREDENTIALS[(start_idx + offset) % FACEPP_CREDENTIALS.len()];
        match detect_with_credential(
            &client,
            image_url,
            &image_bytes,
            content_type.as_deref(),
            credential,
        )
        .await
        {
            Ok(response) => return Ok(response),
            Err(DetectAttemptError::ConcurrencyLimited(error)) => {
                eprintln!(
                    "face++ credential hit concurrency limit, switching credential {}/{}",
                    offset + 1,
                    FACEPP_CREDENTIALS.len()
                );
                last_error = Some(error);
                continue;
            }
            Err(DetectAttemptError::Other(error)) => return Err(error),
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow!("all face++ credentials exhausted")))
}

pub async fn facepp_detect_handler(Json(body): Json<FaceppDetectRequest>) -> impl IntoResponse {
    match detect_face(&body.image_url).await {
        Ok(payload) => (StatusCode::OK, Json(json!(payload))),
        Err(error) => {
            eprintln!("face++ detect failed: {:?}", error);

            let msg = error.to_string();
            let status = if msg.contains("image_url") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };

            (
                status,
                Json(json!({
                    "ok": false,
                    "error": msg
                })),
            )
        }
    }
}
