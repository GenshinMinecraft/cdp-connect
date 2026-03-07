use anyhow::Result;
use chaser_oxide::{Browser, ChaserPage, ChaserProfile};
use futures::StreamExt;

pub async fn get_browser() -> Result<(Browser, ChaserPage)> {
    // let ws_url = "ws://cf-browser-cdp.nayrhit.workers.dev/?token=gmgmgm";
    let ws_url = "ws://container-web.nayrhit.workers.dev/ws";
    let (browser, mut handler) = Browser::connect(ws_url).await?;

    let _handle = tokio::spawn(async move {
        while let Some(h) = handler.next().await {
            if let Err(err) = h {
                eprintln!("Handler error: {:?}", err);
                break;
            }
        }
    });

    println!("已连接到 Cloudflare Browser Rendering...");

    let page = browser.new_page("about:blank").await?;

    let profile = ChaserProfile::windows().build();
    let chaser = ChaserPage::new(page);
    chaser.apply_profile(&profile).await?;

    let ip_info: String = chaser.raw_page()
        .evaluate(r#"
        fetch('https://api.ipify.org?format=json')
            .then(r => r.json())
            .then(data => data.ip)
    "#)
        .await?
        .into_value()?;

    println!("新上下文出口 IP: {}", ip_info);

    Ok((browser, chaser))
}
