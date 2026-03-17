mod screenshot;
mod search;
mod ig_followers;
mod ig_profile;
mod facepp;
mod retry;
mod utils;

use axum::{Router, routing::{get, post}};
use serde::Deserialize;

#[derive(Deserialize)]
struct ScreenshotQuery {
    url: String,
}

#[derive(Deserialize)]
struct SearchQuery {
    search: Option<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Router::new()
        .route("/get", get(screenshot::screenshot_handler))
        .route("/search", get(search::search_handler))
        .route("/ig/followers", get(ig_followers::ig_followers_handler))
        .route("/ig/profile", get(ig_profile::ig_profile_handler))
        .route("/facepp/detect", post(facepp::facepp_detect_handler));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:7080").await?;
    println!("server started on port 7080");

    axum::serve(listener, app).await?;

    Ok(())
}
