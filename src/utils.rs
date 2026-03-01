use anyhow::Result;
use chromiumoxide::cdp::browser_protocol::emulation::{
    SetUserAgentOverrideParams, UserAgentBrandVersion, UserAgentMetadata,
};
use chromiumoxide::{Browser, Handler, Page};
use futures::StreamExt;
use std::thread::JoinHandle;

pub async fn get_browser() -> Result<(Browser, Page)> {
    let ws_url = "ws://cf-browser-cdp.nayrhit.workers.dev/?token=gmgmgm";

    let (mut browser, mut handler) = Browser::connect(ws_url).await?;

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
    // 2. 准备我们要伪造的 UA 字符串 (这里伪造为最新的 Windows Chrome 122)
    let fake_ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36";

    // 3. 构建详细的 UserAgentMetadata (用于绕过高级检测，匹配 Sec-Ch-Ua)
    let ua_metadata = UserAgentMetadata {
        brands: Some(vec![
            UserAgentBrandVersion {
                brand: "Chromium".to_string(),
                version: "145".to_string(),
            },
            UserAgentBrandVersion {
                brand: "Google Chrome".to_string(),
                version: "145".to_string(),
            },
            UserAgentBrandVersion {
                brand: "Not-A.Brand".to_string(),
                version: "24".to_string(), // 模拟真实的浏览器干扰项
            },
        ]),
        full_version_list: Some(vec![
            UserAgentBrandVersion {
                brand: "Chromium".to_string(),
                version: "145.0.0.0".to_string(), // 填入具体的小版本
            },
            UserAgentBrandVersion {
                brand: "Not A Brand".to_string(),
                version: "24.0.0.0".to_string(), // 干扰项也要有伪造的完整版本
            },
            UserAgentBrandVersion {
                brand: "Google Chrome".to_string(),
                version: "145.0.0.0".to_string(),
            },
        ]),
        platform: "Windows".to_string(),
        platform_version: "15.0.0".to_string(),
        architecture: "x86".to_string(),
        model: "".to_string(),
        mobile: false,
        bitness: Some("64".to_string()),
        wow64: Some(false),
        form_factors: Some(vec!["Desktop".to_string()]),
    };

    let ua_cmd = SetUserAgentOverrideParams::builder()
        .user_agent(fake_ua)
        .accept_language("zh-CN,zh;q=0.9,en;q=0.8") // 顺便修改语言
        .platform("Win32") // 修改 navigator.platform
        .user_agent_metadata(ua_metadata)
        .build()
        .unwrap();

    page.execute(ua_cmd).await?;
    println!("User-Agent 修改成功！");

    Ok((browser, page))
}
