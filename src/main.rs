mod screenshot;

use axum::{
    body::Body,
    extract::Query,
    response::IntoResponse,
    routing::get,
    Router,
};
use chromiumoxide::browser::Browser;
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::page::ScreenshotParams;
use futures::StreamExt;
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
struct ScreenshotParams {
    url: String,
}

async fn get_handler(Query(params): Query<ScreenshotParams>) -> impl IntoResponse {
    match capture_screenshot(&params.url).await {
        Ok(screenshot_data) => {
            axum::response::Response::builder()
                .header("Content-Type", "image/png")
                .body(Body::from(screenshot_data))
                .unwrap()
        }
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new().route("/get", get(get_handler));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    println!("服务器启动，监听端口 8080...");

    axum::serve(listener, app).await?;

    Ok(())
}
