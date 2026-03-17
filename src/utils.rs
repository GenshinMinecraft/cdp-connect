use anyhow::{Result, anyhow};
use chaser_oxide::{Browser, ChaserPage, ChaserProfile};
use futures::StreamExt;
use reqwest::{Client, StatusCode};
use serde_json::Value;
use std::time::{Duration, Instant};

const DEFAULT_INSTANCE_ID: &str = "testmode";
const GOOGLE_INSTANCE_ID: &str = "google";
const INSTAGRAM_INSTANCE_ID: &str = "ig";

const ACCESS_TOKEN: &str = "gmgmgm";
const PROXY_URL: &str = "ss://MjAyMi1ibGFrZTMtYWVzLTI1Ni1nY206R2pLaTNPZVhHVUhrcUswVWRxeTQvY1F3YmxYREVreGdyU1puTnlsVXlscz06TDl6THhYcVRGQ2RSTmc5VXF4UVluVnlCcVpnVEJwbU9UM1hLcFAxNzZpaz0@87.83.111.4:34164?type=tcp#yh3i4ocy";
const API_BASE_URL: &str = "http://container-web.nayrhit.workers.dev";
const WS_BASE_URL: &str = "ws://container-web.nayrhit.workers.dev/ws";
const INSTANCE_CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const INSTANCE_READY_TIMEOUT: Duration = Duration::from_secs(45);
const INSTANCE_READY_INTERVAL: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy)]
pub enum BrowserInstance {
    Default,
    Google,
    Instagram,
}

impl BrowserInstance {
    fn instance_id(self) -> &'static str {
        match self {
            BrowserInstance::Default => DEFAULT_INSTANCE_ID,
            BrowserInstance::Google => GOOGLE_INSTANCE_ID,
            BrowserInstance::Instagram => INSTAGRAM_INSTANCE_ID,
        }
    }
}

enum InstanceState {
    Missing,
    Present { proxy: Option<String> },
}

fn normalize_proxy(proxy: Option<String>) -> Option<String> {
    proxy.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

fn ws_connect_url(instance_id: &str) -> String {
    format!("{WS_BASE_URL}?instance={instance_id}&token={ACCESS_TOKEN}")
}

async fn get_instance_state(client: &Client, instance_id: &str) -> Result<InstanceState> {
    let check_url = format!("{API_BASE_URL}/api/instances/{instance_id}");
    let check_res = client
        .get(&check_url)
        .query(&[("token", ACCESS_TOKEN)])
        .send()
        .await?;

    match check_res.status() {
        StatusCode::OK => {
            let payload: Value = check_res.json().await?;
            let proxy = payload
                .get("item")
                .and_then(|item| item.get("proxy"))
                .and_then(|v| v.as_str())
                .map(|v| v.to_string());
            Ok(InstanceState::Present {
                proxy: normalize_proxy(proxy),
            })
        }
        StatusCode::NOT_FOUND => Ok(InstanceState::Missing),
        status => {
            let body = check_res.text().await.unwrap_or_default();
            Err(anyhow!(
                "failed to check instance {instance_id}: status={status}, body={body}"
            ))
        }
    }
}

async fn create_instance_with_proxy(client: &Client, instance_id: &str) -> Result<()> {
    let create_res = client
        .post(format!("{API_BASE_URL}/api/instances"))
        .query(&[("token", ACCESS_TOKEN)])
        .json(&serde_json::json!({
            "instance": instance_id,
            "proxy": PROXY_URL,
            "autoStart": false
        }))
        .send()
        .await?;

    if create_res.status().is_success() || create_res.status() == StatusCode::CONFLICT {
        return Ok(());
    }

    let status = create_res.status();
    let body = create_res.text().await.unwrap_or_default();
    Err(anyhow!(
        "failed to create instance {instance_id}: status={status}, body={body}"
    ))
}

async fn ensure_instance_started_with_proxy(client: &Client, instance_id: &str) -> Result<()> {
    let init_res = client
        .get(format!("{API_BASE_URL}/init"))
        .query(&[
            ("instance", instance_id),
            ("token", ACCESS_TOKEN),
            ("proxy", PROXY_URL),
        ])
        .send()
        .await?;

    if !init_res.status().is_success() {
        let status = init_res.status();
        let body = init_res.text().await.unwrap_or_default();
        return Err(anyhow!(
            "failed to start instance {instance_id} with proxy: status={status}, body={body}"
        ));
    }

    println!("instance started with proxy: {instance_id}");
    Ok(())
}

async fn wait_for_cdp_ready(client: &Client, instance_id: &str) -> Result<()> {
    let ws_http_url = format!("{API_BASE_URL}/ws");
    let started_at = Instant::now();
    let mut last_error = String::new();

    while started_at.elapsed() < INSTANCE_READY_TIMEOUT {
        match client
            .get(&ws_http_url)
            .query(&[("instance", instance_id), ("token", ACCESS_TOKEN)])
            .send()
            .await
        {
            Ok(resp) => {
                if resp.status().is_success() {
                    match resp.json::<Value>().await {
                        Ok(v) if v
                            .get("webSocketDebuggerUrl")
                            .and_then(|url| url.as_str())
                            .is_some() =>
                        {
                            println!("instance cdp ready: {instance_id}");
                            return Ok(());
                        }
                        Ok(_) => {
                            println!("instance /ws responded without debugger url: {instance_id}");
                            return Ok(());
                        }
                        Err(err) => {
                            last_error = format!("invalid /ws response: {err}");
                        }
                    }
                } else {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    last_error = format!("status={status}, body={body}");
                }
            }
            Err(err) => {
                last_error = err.to_string();
            }
        }

        tokio::time::sleep(INSTANCE_READY_INTERVAL).await;
    }

    Err(anyhow!(
        "timed out waiting cdp ready for {instance_id}: {last_error}"
    ))
}

async fn is_cdp_ready(client: &Client, instance_id: &str) -> Result<bool> {
    let ws_http_url = format!("{API_BASE_URL}/ws");
    let resp = client
        .get(&ws_http_url)
        .query(&[("instance", instance_id), ("token", ACCESS_TOKEN)])
        .send()
        .await?;

    if !resp.status().is_success() {
        return Ok(false);
    }

    let payload: Value = resp.json().await?;
    Ok(payload
        .get("webSocketDebuggerUrl")
        .and_then(|url| url.as_str())
        .is_some())
}

async fn ensure_browser_ready(instance_id: &str) -> Result<()> {
    let client = Client::builder().timeout(INSTANCE_CHECK_TIMEOUT).build()?;

    match get_instance_state(&client, instance_id).await? {
        InstanceState::Present { proxy } => {
            if proxy.as_deref() == Some(PROXY_URL) {
                if is_cdp_ready(&client, instance_id).await.unwrap_or(false) {
                    println!("instance already running, skip init: {instance_id}");
                    return Ok(());
                }
                println!("instance exists but not running, init with proxy: {instance_id}");
            } else {
                println!("instance exists but proxy differs, forcing /init proxy: {instance_id}");
            }
        }
        InstanceState::Missing => {
            println!("instance missing, creating: {instance_id}");
            create_instance_with_proxy(&client, instance_id).await?;
            println!("instance create request done: {instance_id}");
        }
    }

    ensure_instance_started_with_proxy(&client, instance_id).await?;
    wait_for_cdp_ready(&client, instance_id).await
}

pub async fn get_browser_for(instance: BrowserInstance) -> Result<(Browser, ChaserPage)> {
    let instance_id = instance.instance_id();
    ensure_browser_ready(instance_id).await?;

    let ws_url = ws_connect_url(instance_id);
    let (browser, mut handler) = Browser::connect(ws_url.as_str()).await?;

    let _handle = tokio::spawn(async move {
        while let Some(h) = handler.next().await {
            if let Err(err) = h {
                eprintln!("handler error: {:?}", err);
                break;
            }
        }
    });

    println!("connected to instance: {instance_id}");

    let page = browser.new_page("about:blank").await?;
    let profile = ChaserProfile::windows().build();
    let chaser = ChaserPage::new(page);
    chaser.apply_profile(&profile).await?;
    Ok((browser, chaser))
}

pub async fn get_browser() -> Result<(Browser, ChaserPage)> {
    get_browser_for(BrowserInstance::Default).await
}
