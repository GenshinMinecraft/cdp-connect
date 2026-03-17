use crate::retry::retry_async;
use crate::utils::{BrowserInstance, get_browser_for};
use anyhow::{Result, anyhow};
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chaser_oxide::ChaserPage;
use chaser_oxide::cdp::browser_protocol::network::{
    EnableParams, Headers, SetExtraHttpHeadersParams,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::time;
use reqwest::Client;

const IG_BASE_URL: &str = "https://www.instagram.com/";
const IG_FOLLOWERS_API_BASE: &str = "https://www.instagram.com/api/v1/friendships";
const IG_PAGE_SIZE: u32 = 25;
const WAIT_READY_TIMEOUT: Duration = Duration::from_secs(20);
const WAIT_READY_INTERVAL: Duration = Duration::from_millis(120);
const DIRECT_HTTP_TIMEOUT: Duration = Duration::from_secs(25);

const IG_REFERER: &str = "https://www.instagram.com/";
const IG_REFERER_FOLLOWERS_BASE: &str = "https://www.instagram.com";
const IG_CSRF_TOKEN: &str = "x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ";
const IG_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36";
const IG_SEC_CH_UA: &str = r#""Not:A-Brand";v="99", "Google Chrome";v="145", "Chromium";v="145""#;
const IG_SEC_CH_UA_FULL_VERSION_LIST: &str = r#""Not:A-Brand";v="99.0.0.0", "Google Chrome";v="145.0.7632.160", "Chromium";v="145.0.7632.160""#;
const IG_COOKIE: &str = r#"mid=aSZtqAALAAEWZXtlOTBWmZ0Ed375; datr=4PWqaf8N1HPYlklEmFLFYD1x; ig_did=F2BCAD10-12F5-4CD5-8914-F9DBD9D142AA; ps_l=1; ps_n=1; ig_nrcb=1; csrftoken=x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ; ds_user_id=44517775538; dpr=1.5; sessionid=44517775538%3ABbYglQ3y7b4kUk%3A24%3AAYgKGvwuvIFRFnh8NAWfz6rylgyC2hE_2oIKy0Rbig; wd=426x898; rur="NHA\05444517775538\0541804568286:01fe475d2ae61776f0b54b54c6bba166bef67e3ee1cad63080245f8ad90952e2c87a154c"; csrftoken=x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ; ds_user_id=44517775538; ig_did=0E9CF1A6-97D1-458D-926F-D69A5324ABF7; mid=aa5U5wALAAErpM1brX3ll1VMz_MT; rur="EAG\05444517775538\0541804863213:01fe2c79de7239fb6e6ff8a87cecc588f7a11d3b4679400ac24586e1631de73d92ec3e13""#;

#[derive(Debug, Deserialize)]
pub(crate) struct IgFollowersQuery {
    userid: String,
    pages: Option<u32>,
    transport: Option<String>,
    referer_username: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BrowserFetchResult {
    ok: bool,
    status: u16,
    status_text: String,
    body: String,
}

#[derive(Debug, Deserialize)]
struct IgFollowersApiResponse {
    #[serde(default)]
    users: Vec<Value>,
    #[serde(default)]
    page_size: Option<u32>,
    #[serde(default)]
    next_max_id: Option<String>,
    #[serde(default)]
    has_more: Option<bool>,
    #[serde(default)]
    status: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    require_login: Option<bool>,
}

#[derive(Debug, Serialize)]
struct IgFollowersResponse {
    ok: bool,
    transport: String,
    userid: String,
    pages: u32,
    page_size: u32,
    max_id: String,
    has_more: bool,
    next_max_id: Option<String>,
    total_users: usize,
    users: Vec<Value>,
}

fn build_followers_api_url(userid: &str, pages: u32) -> Result<(String, String)> {
    let user_id = userid.trim();
    if user_id.is_empty() {
        return Err(anyhow!("userid is required"));
    }
    if !user_id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err(anyhow!("userid must be numeric"));
    }
    if pages == 0 {
        return Err(anyhow!("pages must be >= 1"));
    }

    let max_id = (pages * IG_PAGE_SIZE).to_string();
    let url = format!(
        "{IG_FOLLOWERS_API_BASE}/{user_id}/followers/?count={IG_PAGE_SIZE}&max_id={max_id}&search_surface=follow_list_page"
    );

    Ok((url, max_id))
}

fn build_referer(referer_username: Option<&str>) -> String {
    let Some(username) = referer_username else {
        return IG_REFERER.to_string();
    };

    let clean = username.trim().trim_start_matches('@');
    if clean.is_empty() {
        return IG_REFERER.to_string();
    }

    format!("{IG_REFERER_FOLLOWERS_BASE}/{clean}/followers/")
}

async fn wait_page_ready(chaser: &ChaserPage) -> Result<()> {
    let started_at = Instant::now();

    loop {
        let ready_state: String = chaser
            .raw_page()
            .evaluate("document.readyState")
            .await?
            .into_value()?;

        if ready_state == "complete" {
            return Ok(());
        }

        if started_at.elapsed() >= WAIT_READY_TIMEOUT {
            return Err(anyhow!("instagram page load timeout"));
        }

        time::sleep(WAIT_READY_INTERVAL).await;
    }
}

async fn prepare_instagram_headers(chaser: &ChaserPage, referer: &str) -> Result<()> {
    chaser
        .raw_page()
        .execute(EnableParams::builder().build())
        .await?;

    let headers = json!({
        "accept": "*/*",
        "accept-language": "zh-CN,zh;q=0.9",
        "cache-control": "no-cache",
        "pragma": "no-cache",
        "dnt": "1",
        "priority": "u=1, i",
        "referer": referer,
        "sec-ch-prefers-color-scheme": "dark",
        "sec-ch-ua": IG_SEC_CH_UA,
        "sec-ch-ua-full-version-list": IG_SEC_CH_UA_FULL_VERSION_LIST,
        "sec-ch-ua-mobile": "?0",
        "sec-ch-ua-model": "\"\"",
        "sec-ch-ua-platform": "\"Windows\"",
        "sec-ch-ua-platform-version": "\"19.0.0\"",
        "sec-fetch-dest": "empty",
        "sec-fetch-mode": "cors",
        "sec-fetch-site": "same-origin",
        "user-agent": IG_USER_AGENT,
        "x-asbd-id": "359341",
        "x-csrftoken": IG_CSRF_TOKEN,
        "x-ig-app-id": "936619743392459",
        "x-ig-www-claim": "hmac.AR29G9uQ60w49nue_2ypAhKTVcADRLBjeklVhnV33nCrATYy",
        "x-requested-with": "XMLHttpRequest",
        "x-web-session-id": "zuhwub:jrkcz1:2a1nmu",
        "cookie": IG_COOKIE
    });

    let cmd = SetExtraHttpHeadersParams::new(Headers::new(headers));
    chaser.raw_page().execute(cmd).await?;
    Ok(())
}

fn truncate_preview(value: &str) -> String {
    const MAX: usize = 500;
    if value.chars().count() <= MAX {
        return value.to_string();
    }
    value.chars().take(MAX).collect::<String>() + "..."
}

async fn fetch_followers_via_browser(
    userid: &str,
    pages: u32,
    referer_username: Option<&str>,
) -> Result<IgFollowersResponse> {
    let (api_url, max_id) = build_followers_api_url(userid, pages)?;
    let referer = build_referer(referer_username);

    let (browser, chaser) = get_browser_for(BrowserInstance::Instagram).await?;

    let result = async {
        prepare_instagram_headers(&chaser, referer.as_str()).await?;
        chaser.goto(IG_BASE_URL).await?;
        wait_page_ready(&chaser).await?;

        let api_url_json = serde_json::to_string(&api_url)?;
        let script = format!(
            r#"
(() => {{
  const url = {api_url_json};
  return fetch(url, {{
      method: "GET",
      credentials: "include",
      mode: "same-origin",
      cache: "no-store"
    }})
    .then(async (resp) => {{
      const body = await resp.text();
      return {{
        ok: resp.ok,
        status: resp.status,
        status_text: resp.statusText,
        body
      }};
    }})
    .catch((error) => {{
      return {{
        ok: false,
        status: 0,
        status_text: "fetch_error",
        body: String(error)
      }};
    }});
}})()
"#
        );

        let fetch_result: BrowserFetchResult =
            chaser.raw_page().evaluate(script.as_str()).await?.into_value()?;

        if !fetch_result.ok {
            return Err(anyhow!(
                "instagram request failed: status={}, status_text={}, body={}",
                fetch_result.status,
                fetch_result.status_text,
                truncate_preview(&fetch_result.body)
            ));
        }

        let parsed: IgFollowersApiResponse =
            serde_json::from_str(&fetch_result.body).map_err(|err| {
                anyhow!(
                    "failed to parse instagram response: {}, body={}",
                    err,
                    truncate_preview(&fetch_result.body)
                )
            })?;

        if parsed.status != "ok" {
            return Err(anyhow!(
                "instagram api returned non-ok status: {}, message={:?}, require_login={:?}",
                parsed.status,
                parsed.message,
                parsed.require_login
            ));
        }

        Ok(IgFollowersResponse {
            ok: true,
            transport: "browser".to_string(),
            userid: userid.to_string(),
            pages,
            page_size: parsed.page_size.unwrap_or(IG_PAGE_SIZE),
            max_id,
            has_more: parsed.has_more.unwrap_or(false),
            next_max_id: parsed.next_max_id,
            total_users: parsed.users.len(),
            users: parsed.users,
        })
    }
    .await;

    // Keep shared Chrome runtime alive; only close this CDP session handle.
    drop(browser);
    result
}

async fn fetch_followers_via_direct_http(
    userid: &str,
    pages: u32,
    referer_username: Option<&str>,
) -> Result<IgFollowersResponse> {
    let (api_url, max_id) = build_followers_api_url(userid, pages)?;
    let referer = build_referer(referer_username);
    let client = Client::builder().timeout(DIRECT_HTTP_TIMEOUT).build()?;

    let resp = client
        .get(&api_url)
        .header("accept", "*/*")
        .header("accept-language", "zh-CN,zh;q=0.9")
        .header("cache-control", "no-cache")
        .header("pragma", "no-cache")
        .header("dnt", "1")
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
        .header("x-asbd-id", "359341")
        .header("x-csrftoken", IG_CSRF_TOKEN)
        .header("x-ig-app-id", "936619743392459")
        .header("x-ig-www-claim", "hmac.AR29G9uQ60w49nue_2ypAhKTVcADRLBjeklVhnV33nCrATYy")
        .header("x-requested-with", "XMLHttpRequest")
        .header("x-web-session-id", "zuhwub:jrkcz1:2a1nmu")
        .header("cookie", IG_COOKIE)
        .send()
        .await?;

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "instagram direct request failed: status={}, body={}",
            status,
            truncate_preview(&body)
        ));
    }

    let parsed: IgFollowersApiResponse = serde_json::from_str(&body).map_err(|err| {
        anyhow!(
            "failed to parse instagram direct response: {}, body={}",
            err,
            truncate_preview(&body)
        )
    })?;

    if parsed.status != "ok" {
        return Err(anyhow!(
            "instagram api returned non-ok status: {}, message={:?}, require_login={:?}",
            parsed.status,
            parsed.message,
            parsed.require_login
        ));
    }

    Ok(IgFollowersResponse {
        ok: true,
        transport: "direct".to_string(),
        userid: userid.to_string(),
        pages,
        page_size: parsed.page_size.unwrap_or(IG_PAGE_SIZE),
        max_id,
        has_more: parsed.has_more.unwrap_or(false),
        next_max_id: parsed.next_max_id,
        total_users: parsed.users.len(),
        users: parsed.users,
    })
}

pub async fn ig_followers_handler(Query(params): Query<IgFollowersQuery>) -> impl IntoResponse {
    let pages = params.pages.unwrap_or(1);
    let referer_username = params.referer_username.as_deref();
    let transport = params
        .transport
        .as_deref()
        .unwrap_or("direct")
        .to_ascii_lowercase();

    let result = retry_async("ig followers request", |_| async {
        match transport.as_str() {
            "direct" => fetch_followers_via_direct_http(&params.userid, pages, referer_username).await,
            "browser" => fetch_followers_via_browser(&params.userid, pages, referer_username).await,
            "auto" => {
                match fetch_followers_via_direct_http(&params.userid, pages, referer_username).await {
                    Ok(v) => Ok(v),
                    Err(first_err) => {
                        eprintln!("direct transport failed, fallback to browser: {:?}", first_err);
                        fetch_followers_via_browser(&params.userid, pages, referer_username).await
                    }
                }
            }
            _ => Err(anyhow!("transport must be one of: direct, browser, auto")),
        }
    })
    .await;

    match result {
        Ok(payload) => (StatusCode::OK, axum::Json(json!(payload))),
        Err(error) => {
            eprintln!("ig followers request failed: {:?}", error);

            let msg = error.to_string();
            let status = if msg.contains("userid")
                || msg.contains("pages")
                || msg.contains("numeric")
                || msg.contains("transport")
            {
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
