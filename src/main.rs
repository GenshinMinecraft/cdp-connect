mod screenshot;
mod utils;

use axum::{Router, routing::get};
use serde::Deserialize;

#[derive(Deserialize)]
struct ScreenshotQuery {
    url: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new().route("/get", get(screenshot::screenshot_handler));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    println!("服务器启动，监听端口 8080...");

    axum::serve(listener, app).await?;

    Ok(())
}
