use crate::ScreenshotQuery;
use crate::utils::get_browser;
use anyhow::Result;
use axum::body::Body;
use axum::extract::Query;
use axum::response::IntoResponse;
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::page::ScreenshotParams;
use chromiumoxide::{Browser, Page};
use futures::StreamExt;
use rand::{Rng, RngExt};
use serde_json::Value;
use std::time::Duration;
use tokio::time;
use tokio::time::sleep;

async fn capture_screenshot(url: &str) -> Result<Vec<u8>> {
    let (mut browser, page) = get_browser().await?;

    let page = page.goto(url).await?;

    let viewport_cmd = SetDeviceMetricsOverrideParams::builder()
        .width(1920)
        .height(1080)
        .device_scale_factor(1.0)
        .mobile(false)
        .build()
        .unwrap();

    page.execute(viewport_cmd).await?;

    println!("正在加载网页...");

    page.wait_for_navigation().await?;
    loop {
        let ready_state: String = page.evaluate("document.readyState").await?.into_value()?;

        if ready_state == "complete" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    let is_turnstile_present: Result<bool, _> = page
        .evaluate("typeof window.turnstile !== 'undefined'")
        .await?
        .into_value();

    match is_turnstile_present {
        Ok(true) => {
            println!("检测到 Cloudflare Turnstile！");
            time::sleep(Duration::from_secs(5)).await;
            pass(&page).await?;
        }
        Ok(false) => println!("未发现 Turnstile 对象。"),
        Err(e) => eprintln!("执行 JS 检测失败: {:?}", e),
    }

    println!("正在截图...");
    let screenshot_data = page.screenshot(ScreenshotParams::default()).await?;

    browser.close().await?;

    Ok(screenshot_data)
}

pub async fn screenshot_handler(Query(params): Query<ScreenshotQuery>) -> impl IntoResponse {
    match capture_screenshot(&params.url).await {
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

pub async fn pass(page: &Page) -> Result<()> {
    // 2. 注入 JS 获取 iframe 在屏幕上的绝对坐标
    let js_code = r#"
    (() => {
        const iframe = document.querySelector('iframe[src*="challenges.cloudflare.com"]');
        if (!iframe) return null;
        const rect = iframe.getBoundingClientRect();
        // 返回 iframe 的起始坐标和尺寸
        return {
            left: rect.left,
            top: rect.top,
            width: rect.width,
            height: rect.height
        };
    })()
"#;

    let rect: Value = page.evaluate(js_code).await?.into_value()?;

    if rect.is_null() {
        println!("未找到 Turnstile iframe 坐标。");
    }

    // 3. 计算复选框的目标坐标
    // Turnstile 复选框通常在 iframe 内部的左侧。
    let target_x = rect["left"].as_f64().unwrap() + 30.0;
    let target_y = rect["top"].as_f64().unwrap() + (rect["height"].as_f64().unwrap() / 2.0);

    println!("计算出复选框坐标: x={}, y={}", target_x, target_y);

    // 4. 模拟人类鼠标轨迹 (从 0,0 移动到目标坐标)
    let mut rng = rand::rng();
    let mut current_x = 0.0;
    let mut current_y = 0.0;
    let steps = 25; // 分 25 步移过去

    for i in 1..=steps {
        // 简单的线性插值加上一点随机抖动 (Jitter)
        let progress = i as f64 / steps as f64;

        // 加上 -2 到 +2 的随机抖动，让轨迹不那么笔直
        let jitter_x = rng.random_range(-2.0..2.0);
        let jitter_y = rng.random_range(-2.0..2.0);

        current_x = (target_x * progress) + if i == steps { 0.0 } else { jitter_x };
        current_y = (target_y * progress) + if i == steps { 0.0 } else { jitter_y };

        // 发送鼠标移动的 CDP 指令
        let move_cmd = DispatchMouseEventParams::builder()
            .r#type(DispatchMouseEventType::MouseMoved)
            .x(current_x)
            .y(current_y)
            .build()
            .unwrap();

        page.execute(move_cmd).await?;

        // 每次移动休眠 5 到 15 毫秒
        let delay = rng.random_range(5..15);
        sleep(Duration::from_millis(delay)).await;
    }

    // 停顿一下，假装人类在看复选框
    sleep(Duration::from_millis(rng.random_range(100..300))).await;

    // 5. 执行拟人化点击 (Mouse Down -> Delay -> Mouse Up)
    println!("执行鼠标点击...");

    // 按下鼠标左键
    let mouse_down = DispatchMouseEventParams::builder()
        .r#type(DispatchMouseEventType::MousePressed)
        .x(target_x)
        .y(target_y)
        .button(MouseButton::Left)
        .click_count(1)
        .build()
        .unwrap();
    page.execute(mouse_down).await?;

    // 核心：按下和松开之间必须有延迟！通常人类在 50ms - 150ms 之间
    let click_delay = rng.random_range(60..120);
    sleep(Duration::from_millis(click_delay)).await;

    // 松开鼠标左键
    let mouse_up = DispatchMouseEventParams::builder()
        .r#type(DispatchMouseEventType::MouseReleased)
        .x(target_x)
        .y(target_y)
        .button(MouseButton::Left)
        .click_count(1)
        .build()
        .unwrap();
    page.execute(mouse_up).await?;

    println!("点击完成，等待验证结果...");

    // 6. 等待并检查是否通过 (根据页面实际情况调整)
    sleep(Duration::from_secs(5)).await;

    Ok(())
}
