use std::time::Duration;
use chromiumoxide::Browser;
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::page::ScreenshotParams;
use futures::StreamExt;

pub async fn capture_screenshot(url: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let ws_url = "ws://cf-browser-cdp.nayrhit.workers.dev/?token=gmgmgm";

    let (mut browser, mut handler) = Browser::connect(ws_url).await?;

    let handle = tokio::spawn(async move {
        while let Some(h) = handler.next().await {
            if let Err(err) = h {
                eprintln!("Handler error: {:?}", err);
                break;
            }
        }
    });

    println!("已连接到 Cloudflare Browser Rendering...");

    let page = browser.new_page(url).await?;

    let viewport_cmd = SetDeviceMetricsOverrideParams::builder()
        .width(1920)
        .height(1080)
        .device_scale_factor(1.0)
        .mobile(false)
        .build()?;

    page.execute(viewport_cmd).await?;

    println!("正在加载网页...");

    page.wait_for_navigation().await?;
    loop {
        let ready_state: String = page
            .evaluate("document.readyState")
            .await?
            .into_value()?;

        if ready_state == "complete" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    
    println!("正在截图...");
    let screenshot_data = page.screenshot(ScreenshotParams::default()).await?;

    browser.close().await?;
    let _ = handle.await;

    Ok(screenshot_data)
}
