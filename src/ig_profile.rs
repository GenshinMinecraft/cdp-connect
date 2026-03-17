use anyhow::{Result, anyhow};
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use crate::retry::retry_async;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const IG_GRAPHQL_URL: &str = "https://www.instagram.com/graphql/query";
const IG_TIMEOUT: Duration = Duration::from_secs(25);

const IG_ORIGIN: &str = "https://www.instagram.com";
const IG_REFERER_BASE: &str = "https://www.instagram.com";
const IG_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36";
const IG_SEC_CH_UA: &str = r#""Not:A-Brand";v="99", "Google Chrome";v="145", "Chromium";v="145""#;
const IG_SEC_CH_UA_FULL_VERSION_LIST: &str = r#""Not:A-Brand";v="99.0.0.0", "Google Chrome";v="145.0.7632.160", "Chromium";v="145.0.7632.160""#;
const IG_CSRF_TOKEN: &str = "x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ";

const AV: &str = "17841444626154721";
const FORM_D: &str = "www";
const FORM_USER: &str = "0";
const FORM_A: &str = "1";
const FORM_REQ: &str = "1";
const FORM_HS: &str = "20526.HYP:instagram_web_pkg.2.1...0";
const FORM_DPR: &str = "1";
const FORM_CCG: &str = "UNKNOWN";
const FORM_REV: &str = "1035154522";
const FORM_S: &str = "zy3ffh:rahltx:aqdcxw";
const FORM_HSI: &str = "7616914206281862879";
const FORM_DYN: &str = "7xeUjG1mxu1syUbFp41twpUnwgU7SbzEdF8aUco2qwJxS0k24o0B-q1ew6ywaq0yE462mcw5Mx62G5UswoEcE7O2l0Fwqo31w9O1lwxwQzXwae4UaEW2G0AEco5G0zK5o4q3y1Sw62wLyES1TwTU9UaQ0Lo6-3u2WE5B08-269wr86C1mgcEed6goK2O4UrAwCAxW1oxe6U3UyVrx60hK3KawOwi84q2i1cw";
const FORM_CSR: &str = "gFd24aOIbN75FPsllN5hq9BPOh2OdlRp4BWAhoDpWKnBxHDc8FpeKQh5CQnB-WgPytkhALQFVGypXUHgjZBDyoy79UACQn-FF25jADGApdpqgGHXAxeiviVp9aCwAAy4iKdByV9J2oSdz-4VayQvjGq8hVei9pppBQHgy4QeypUhz9HKLAyVe4onWyp8Hy8-8y9eUkxaufDy8uCCCxy0Y-EdC2Gaw05N1Dg32woEWucwtVawu8rw68A80jSbwjbAEM3Cw2Mo2sg0E8w0NKaw2IC04gC7ksi2Wfg6ipN0uxepwfm08Wo7C9gK8wtU9m1Tw61wnFRe1lxvwjVFDyVdxyqi8w9u36my5yawHw7-w3v8cElAwaK680eDU0XG02nm064E0adu0I81eE";
const FORM_HSDP: &str = "l0IA3g4RL4Fjq2cj5nb2-Kx5etYPV-FO99jDG99Bzp8LA4ah3x8lc2pMWN4oA2ac84V44C7E4e1MzQ5d0Bwhojga6IMRwUzogxyq686djwgEtxm7Egy8S7EhwJwxxu2Oucxa13K2W4E8oC1BByE2dDBwem2Waw7ww3i84y0pG09LAwlo0NfweScw7swlo2Uwh8nzU3Mg7i087AwgEb8y_wywtE1Po3ng0F20_833w";
const FORM_HBLP: &str = "0dy1yw-wAwUwrob84q2G1iwkUWUgxGewqUJ0xyVoGXxy7oIw-bz9FEhK5pEmwk89EtxfxKEgy8S58CVpXwFwxxiEtzFVpEWUqwAKUK2513wxyo4e26mawmEcFVu2q12wuovzEG1VwOwd-1jwgo2uwWw2b8lwOw4jw8q0Xo3fwb6i1lw2Bqnwtu0Xt2oW0pa3G1lwGwnEaHxG2C5U-0Qoug7ifxe0NU7i1mwqokxt0Iyb-2a1uzEy2S13wko5q1ZgcU2Rwxg0yq1Fw8G1LU33w8q";
const FORM_SJSP: &str = "l0IA3g4RL4Fjq2cj5nb6PlHEhjDvc-vGviikVWyqVoSidwHxxwCsez1yg8EMwogio3zg";
const FORM_COMET_REQ: &str = "7";
const FORM_FB_DTSG: &str =
    "NAftACi6lebnyKdJluzf18-vm34zvqcuVDrHcAYOWuLFiLXruVZUMeA:17865553615041151:1772811991";
const FORM_JAZOEST: &str = "26485";
const FORM_LSD: &str = "bwWvV5xcQgSgVmLogO19Tr";
const FORM_SPIN_R: &str = "1035154522";
const FORM_SPIN_B: &str = "trunk";
const FORM_SPIN_T: &str = "1773451037";
const FORM_FB_API_CALLER_CLASS: &str = "RelayModern";
const FORM_FB_API_REQ_FRIENDLY_NAME: &str = "PolarisProfilePageContentQuery";
const FORM_SERVER_TIMESTAMPS: &str = "true";
const FORM_DOC_ID: &str = "34272012165747896";

#[derive(Debug, Deserialize)]
pub(crate) struct IgProfileQuery {
    id: String,
    referer_username: Option<String>,
}

#[derive(Debug, Serialize)]
struct IgProfileResponse {
    ok: bool,
    id: String,
    payload: Value,
}

fn truncate_preview(value: &str) -> String {
    const MAX: usize = 500;
    if value.chars().count() <= MAX {
        return value.to_string();
    }
    value.chars().take(MAX).collect::<String>() + "..."
}

fn build_referer(referer_username: Option<&str>) -> String {
    let Some(username) = referer_username else {
        return format!("{IG_REFERER_BASE}/");
    };

    let clean = username.trim().trim_start_matches('@');
    if clean.is_empty() {
        return format!("{IG_REFERER_BASE}/");
    }

    format!("{IG_REFERER_BASE}/{clean}/")
}

fn build_variables(id: &str) -> String {
    json!({
        "enable_integrity_filters": true,
        "id": id,
        "render_surface": "PROFILE",
        "__relay_internal__pv__PolarisCannesGuardianExperienceEnabledrelayprovider": true,
        "__relay_internal__pv__PolarisCASB976ProfileEnabledrelayprovider": false,
        "__relay_internal__pv__PolarisWebSchoolsEnabledrelayprovider": false,
        "__relay_internal__pv__PolarisRepostsConsumptionEnabledrelayprovider": false
    })
    .to_string()
}

fn build_form(id: &str) -> Vec<(&'static str, String)> {
    vec![
        ("av", AV.to_string()),
        ("__d", FORM_D.to_string()),
        ("__user", FORM_USER.to_string()),
        ("__a", FORM_A.to_string()),
        ("__req", FORM_REQ.to_string()),
        ("__hs", FORM_HS.to_string()),
        ("dpr", FORM_DPR.to_string()),
        ("__ccg", FORM_CCG.to_string()),
        ("__rev", FORM_REV.to_string()),
        ("__s", FORM_S.to_string()),
        ("__hsi", FORM_HSI.to_string()),
        ("__dyn", FORM_DYN.to_string()),
        ("__csr", FORM_CSR.to_string()),
        ("__hsdp", FORM_HSDP.to_string()),
        ("__hblp", FORM_HBLP.to_string()),
        ("__sjsp", FORM_SJSP.to_string()),
        ("__comet_req", FORM_COMET_REQ.to_string()),
        ("fb_dtsg", FORM_FB_DTSG.to_string()),
        ("jazoest", FORM_JAZOEST.to_string()),
        ("lsd", FORM_LSD.to_string()),
        ("__spin_r", FORM_SPIN_R.to_string()),
        ("__spin_b", FORM_SPIN_B.to_string()),
        ("__spin_t", FORM_SPIN_T.to_string()),
        ("fb_api_caller_class", FORM_FB_API_CALLER_CLASS.to_string()),
        (
            "fb_api_req_friendly_name",
            FORM_FB_API_REQ_FRIENDLY_NAME.to_string(),
        ),
        ("server_timestamps", FORM_SERVER_TIMESTAMPS.to_string()),
        ("variables", build_variables(id)),
        ("doc_id", FORM_DOC_ID.to_string()),
    ]
}

async fn fetch_profile(id: &str, referer_username: Option<&str>) -> Result<IgProfileResponse> {
    let user_id = id.trim();
    if user_id.is_empty() {
        return Err(anyhow!("id is required"));
    }
    if !user_id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(anyhow!("id must be numeric"));
    }

    let referer = build_referer(referer_username);
    let form = build_form(user_id);
    let client = Client::builder().timeout(IG_TIMEOUT).build()?;

    let resp = client
        .post(IG_GRAPHQL_URL)
        .header("accept", "*/*")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .header("cache-control", "no-cache")
        .header("content-type", "application/x-www-form-urlencoded")
        .header("dnt", "1")
        .header("origin", IG_ORIGIN)
        .header("pragma", "no-cache")
        .header("priority", "u=1, i")
        .header("referer", referer.as_str())
        .header("sec-ch-prefers-color-scheme", "dark")
        .header("sec-ch-ua", IG_SEC_CH_UA)
        .header("sec-ch-ua-full-version-list", IG_SEC_CH_UA_FULL_VERSION_LIST)
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-model", "\"\"")
        .header("sec-ch-ua-platform", "\"Windows\"")
        .header("sec-ch-ua-platform-version", "\"19.0.0\"")
        .header("sec-fetch-dest", "empty")
        .header("sec-fetch-mode", "cors")
        .header("sec-fetch-site", "same-origin")
        .header("user-agent", IG_USER_AGENT)
        .header("x-csrftoken", IG_CSRF_TOKEN)
        .form(&form)
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "instagram graphql request failed: status={}, body={}",
            status,
            truncate_preview(&body)
        ));
    }

    let payload: Value = serde_json::from_str(&body).map_err(|err| {
        anyhow!(
            "failed to parse instagram graphql response: {}, body={}",
            err,
            truncate_preview(&body)
        )
    })?;

    if payload.get("status").and_then(|v| v.as_str()) != Some("ok") {
        return Err(anyhow!(
            "instagram graphql returned non-ok payload: {}",
            truncate_preview(&body)
        ));
    }

    Ok(IgProfileResponse {
        ok: true,
        id: user_id.to_string(),
        payload,
    })
}

pub async fn ig_profile_handler(Query(params): Query<IgProfileQuery>) -> impl IntoResponse {
    match retry_async("ig profile request", |_| {
        fetch_profile(&params.id, params.referer_username.as_deref())
    })
    .await
    {
        Ok(payload) => (StatusCode::OK, axum::Json(json!(payload))),
        Err(error) => {
            eprintln!("ig profile request failed: {:?}", error);

            let msg = error.to_string();
            let status = if msg.contains("id is required") || msg.contains("numeric") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };

            (
                status,
                axum::Json(json!({
                    "ok": false,
                    "error": msg
                })),
            )
        }
    }
}
