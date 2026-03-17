use crate::ScreenshotQuery;
use crate::retry::retry_async;
use crate::utils::get_browser;
use anyhow::Result;
use axum::body::Body;
use axum::extract::Query;
use axum::response::IntoResponse;
use chaser_oxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chaser_oxide::page::ScreenshotParams;
use std::time::Duration;

async fn capture_screenshot(url: &str) -> Result<Vec<u8>> {
    let (browser, chaser) = get_browser().await?;

    chaser.goto(url).await?;

    let viewport_cmd = SetDeviceMetricsOverrideParams::builder()
        .width(1920)
        .height(1080)
        .device_scale_factor(1.0)
        .mobile(false)
        .build()
        .unwrap();

    chaser.raw_page().execute(viewport_cmd).await?;

    println!("正在加载网页...");

    chaser.raw_page().wait_for_navigation().await?;
    loop {
        let ready_state: String = chaser
            .raw_page()
            .evaluate("document.readyState")
            .await?
            .into_value()?;

        if ready_state == "complete" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let is_turnstile_present: Result<bool, _> = chaser
        .raw_page()
        .evaluate("typeof window.turnstile !== 'undefined'")
        .await?
        .into_value();

    match is_turnstile_present {
        Ok(true) => {
            println!("检测到 Cloudflare Turnstile！");
        }
        Ok(false) => println!("未发现 Turnstile 对象。"),
        Err(e) => eprintln!("执行 JS 检测失败: {:?}", e),
    }

    println!("正在截图...");
    let screenshot_data = chaser
        .raw_page()
        .screenshot(ScreenshotParams::default())
        .await?;

    // Don't terminate the shared Chrome process. Only drop the CDP session.
    drop(browser);

    Ok(screenshot_data)
}

pub async fn screenshot_handler(Query(params): Query<ScreenshotQuery>) -> impl IntoResponse {
    match retry_async("screenshot capture", |_| capture_screenshot(&params.url)).await {
        Ok(screenshot_data) => axum::response::Response::builder()
            .header("Content-Type", "image/png")
            .body(Body::from(screenshot_data))
            .unwrap(),
        Err(e) => {
            eprintln!("截图失败: {:?}", e);
            axum::response::Response::builder()
                .status(500)
                .header("Content-Type", "text/plain")
                .body(Body::from(format!("截图失败: {}", e)))
                .unwrap()
        }
    }
}
