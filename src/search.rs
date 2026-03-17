use crate::SearchQuery;
use crate::retry::retry_async;
use crate::utils::{BrowserInstance, get_browser_for};
use anyhow::{Result, anyhow};
use axum::extract::Query;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chaser_oxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{Duration, Instant};
use tokio::time;
use url::Url;

#[derive(Debug, Serialize, Deserialize)]
struct SearchResultItem {
    rank: usize,
    title: String,
    detail: String,
    link: String,
    display_link: String,
}

#[derive(Debug, Deserialize)]
struct SearchDomState {
    ready: bool,
    has_results: bool,
    blocked: bool,
}

#[derive(Debug, Serialize)]
struct SearchResponse {
    ok: bool,
    query_url: String,
    final_url: String,
    page_title: String,
    blocked: bool,
    total_results: usize,
    results: Vec<SearchResultItem>,
}

const READY_CHECK_INTERVAL_MS: u64 = 100;
const RESULTS_CHECK_INTERVAL_MS: u64 = 200;
const WAIT_READY_TIMEOUT: Duration = Duration::from_secs(20);
const WAIT_RESULTS_TIMEOUT: Duration = Duration::from_secs(20);
const GOOGLE_SEARCH_BASE: &str = "https://www.google.com/search";

fn build_google_search_url(keyword: &str) -> Result<String> {
    let keyword = keyword.trim();
    if keyword.is_empty() {
        return Err(anyhow!("search 参数不能为空"));
    }

    let mut url = Url::parse(GOOGLE_SEARCH_BASE).map_err(|e| anyhow!("构建 Google 搜索 URL 失败: {}", e))?;
    url.query_pairs_mut().append_pair("q", keyword);
    Ok(url.to_string())
}

fn is_likely_blocked(final_url: &str, page_title: &str, dom_blocked: bool) -> bool {
    if dom_blocked {
        return true;
    }

    if let Ok(url) = Url::parse(final_url) {
        let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
        let path = url.path().to_ascii_lowercase();
        if host.ends_with("google.com")
            && (path.starts_with("/sorry")
                || path.contains("/sorry/")
                || path.starts_with("/interstitial"))
        {
            return true;
        }
    }

    let title = page_title.to_ascii_lowercase();
    title.contains("unusual traffic")
        || title.contains("detected unusual traffic")
        || title.contains("our systems have detected")
}

async fn wait_page_ready(chaser: &chaser_oxide::ChaserPage) -> Result<()> {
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

        if started_at.elapsed() > WAIT_READY_TIMEOUT {
            return Err(anyhow!("页面加载超时，document.readyState 未达到 complete"));
        }

        time::sleep(Duration::from_millis(READY_CHECK_INTERVAL_MS)).await;
    }
}

async fn wait_search_results_ready(chaser: &chaser_oxide::ChaserPage) -> Result<SearchDomState> {
    let started_at = Instant::now();

    loop {
        let state: SearchDomState = chaser
            .raw_page()
            .evaluate(
                r##"
(() => {
  const bodyText = (document.body?.innerText || "").toLowerCase();
  const blocked =
    location.pathname.startsWith("/sorry") ||
    location.pathname.includes("/sorry/") ||
    location.pathname.startsWith("/interstitial") ||
    bodyText.includes("unusual traffic") ||
    bodyText.includes("detected unusual traffic") ||
    bodyText.includes("our systems have detected") ||
    bodyText.includes("captcha") ||
    bodyText.includes("我们的系统检测到") ||
    bodyText.includes("非正常流量");

  return {
    ready: document.readyState === "complete",
    has_results: document.querySelectorAll("#search h3").length > 0,
    blocked,
  };
})()
"##,
            )
            .await?
            .into_value()?;

        if state.ready && (state.has_results || state.blocked) {
            return Ok(state);
        }

        if started_at.elapsed() > WAIT_RESULTS_TIMEOUT {
            return Ok(state);
        }

        time::sleep(Duration::from_millis(RESULTS_CHECK_INTERVAL_MS)).await;
    }
}

async fn fetch_search_results(search_url: &str) -> Result<SearchResponse> {
    let parsed = Url::parse(search_url).map_err(|e| anyhow!("无效 URL: {}", e))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(anyhow!("URL 仅支持 http 或 https"));
    }

    let (browser, chaser) = get_browser_for(BrowserInstance::Google).await?;

    chaser.goto(search_url).await?;

    let viewport_cmd = SetDeviceMetricsOverrideParams::builder()
        .width(1920)
        .height(1080)
        .device_scale_factor(1.0)
        .mobile(false)
        .build()
        .unwrap();
    chaser.raw_page().execute(viewport_cmd).await?;

    // 页面可能存在重定向，先等待一次导航，再等待 readyState=complete。
    let _ = time::timeout(
        Duration::from_secs(15),
        chaser.raw_page().wait_for_navigation(),
    )
    .await;
    wait_page_ready(&chaser).await?;
    let dom_state = wait_search_results_ready(&chaser).await?;

    let final_url: String = chaser
        .raw_page()
        .evaluate("window.location.href")
        .await?
        .into_value()?;
    let page_title: String = chaser
        .raw_page()
        .evaluate("document.title")
        .await?
        .into_value()?;
    let blocked = is_likely_blocked(&final_url, &page_title, dom_state.blocked);

    let results: Vec<SearchResultItem> = chaser
        .raw_page()
        .evaluate(
            r##"
(() => {
  const output = [];
  const seen = new Set();
  const searchRoot = document.querySelector("#search");
  if (!searchRoot) return output;
  const headings = Array.from(searchRoot.querySelectorAll("h3"));

  const normalizeLink = (raw) => {
    if (!raw) return "";
    try {
      const absolute = new URL(raw, location.href);
      if (absolute.pathname === "/url") {
        const target = absolute.searchParams.get("q") || absolute.searchParams.get("url");
        if (target) return target.trim();
      }
      return absolute.toString();
    } catch (_) {
      return raw;
    }
  };

  const isLikelyGoogleInternal = (link) => {
    try {
      const u = new URL(link);
      const host = (u.hostname || "").toLowerCase();
      const path = (u.pathname || "").toLowerCase();
      if (!host.startsWith("www.google.") && !host.startsWith("google.")) return false;
      if (path.startsWith("/url")) return false;
      return (
        path.startsWith("/search") ||
        path.startsWith("/imgres") ||
        path.startsWith("/preferences") ||
        path.startsWith("/setprefs") ||
        path.startsWith("/account") ||
        path.startsWith("/sorry")
      );
    } catch (_) {
      return false;
    }
  };

  for (const h3 of headings) {
    const anchor = h3.closest("a[href]") || h3.parentElement?.querySelector("a[href]");
    if (!anchor) continue;

    const title = (h3.textContent || "").trim();
    if (!title) continue;

    const link = normalizeLink(anchor.getAttribute("href") || anchor.href || "");
    if (!/^https?:\/\//i.test(link)) continue;
    if (isLikelyGoogleInternal(link)) continue;

    const block =
      h3.closest("div.tF2Cxc, div.g, div.MjjYud, div.wHYlTd, div[data-hveid]") ||
      anchor.closest("div");
    const detailNode = block?.querySelector(
      "div.VwiC3b, span.aCOpRe, div[data-sncf], div.IsZvec, div[data-content-feature='1'], div.s3v9rd"
    );
    const detail = detailNode ? (detailNode.textContent || "").trim() : "";

    const dedupeKey = `${title}||${link}`;
    if (seen.has(dedupeKey)) continue;
    seen.add(dedupeKey);

    let displayLink = "";
    try {
      displayLink = new URL(link).hostname;
    } catch (_) {}

    output.push({
      rank: output.length + 1,
      title,
      detail,
      link,
      display_link: displayLink
    });

    if (output.length >= 20) break;
  }

  return output;
})()
"##,
        )
        .await?
        .into_value()?;

    // Don't terminate the shared Chrome process. Only drop the CDP session.
    drop(browser);

    Ok(SearchResponse {
        ok: true,
        query_url: search_url.to_string(),
        final_url,
        page_title,
        blocked,
        total_results: results.len(),
        results,
    })
}

pub async fn search_handler(Query(params): Query<SearchQuery>) -> impl IntoResponse {
    let Some(search) = params.search.as_deref() else {
        return (
            StatusCode::BAD_REQUEST,
            axum::Json(json!({
                "ok": false,
                "error": "缺少 search 参数"
            })),
        );
    };

    let search_url = match build_google_search_url(search) {
        Ok(url) => url,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({
                    "ok": false,
                    "error": error.to_string()
                })),
            );
        }
    };

    match retry_async("search request", |_| fetch_search_results(&search_url)).await {
        Ok(payload) => (StatusCode::OK, axum::Json(json!(payload))),
        Err(error) => {
            eprintln!("搜索结果解析失败: {:?}", error);

            let message = error.to_string();
            let status = if message.contains("无效 URL") || message.contains("仅支持") {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };

            (
                status,
                axum::Json(json!({
                    "ok": false,
                    "error": message
                })),
            )
        }
    }
}
