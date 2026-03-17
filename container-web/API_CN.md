# API 文档（中文）

本文档描述 `src/index.ts` 当前实现的 HTTP / WebSocket API 行为。

## 维护规则

- 只要 `src/index.ts` 的路由、请求参数、响应字段、鉴权逻辑、状态码、Cookie 名称、URL 格式发生变化，必须在同一改动中同步更新本文档。
- `API.md` 与 `API_CN.md` 必须保持同步，后续 API 变更时两份文档都要更新。

## 基础地址

- 线上示例：`https://container-web.nayrhit.workers.dev`
- 本地示例：`http://127.0.0.1:8787`

## 鉴权

除 `GET /healthz` 外，所有路由都需要鉴权。

### 服务端 token

- 密钥名：`ACCESS_TOKEN`
- 若未配置，受保护接口返回 `503`：
  - `Server access token is not configured.`

### 客户端 token 读取顺序

服务端按以下顺序读取 token：

1. `Authorization: Bearer <token>`
2. Query 参数 `token`
3. 同源 `Referer` 中的 `token`（用于 noVNC 静态资源首屏竞态兜底）
4. Cookie `browser_auth_token`

鉴权失败返回：

- `401 Unauthorized`
- 响应头 `WWW-Authenticate: Bearer`

### noVNC 静态资源放行逻辑

对于 noVNC 静态资源路径，在 token 缺失但“实例上下文有效”时允许访问：

- 路径：`/vnc.html`、`/vnc_lite.html`、`/favicon.ico`、`/app/*`、`/core/*`、`/vendor/*`
- 有效实例上下文：query 或 `browser_instance` cookie 中存在合法 `instance`（匹配正则）

说明：WebSocket / 控制类接口仍按正常 token 鉴权。

## Cookie

非 WebSocket 响应会设置两个 HttpOnly Cookie：

1. `browser_instance`
2. `browser_auth_token`

属性：

- `Path=/`
- `HttpOnly`
- `SameSite=Lax`
- HTTPS 下带 `Secure`

## 实例 ID 规则

- 正则：`^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,127}$`

## 代理参数规则

- 参数名：`proxy`
- 最大长度：`4096`
- `/init` 中会用原始 query 解析 `proxy`，避免特殊字符被破坏
- 传入时建议对整段代理 URL 做 URL 编码

当前支持协议（来自镜像内转换器）：

- `trojan://`
- `vless://`
- `vmess://`
- `ss://`
- `socks://`、`socks4://`、`socks4a://`、`socks5://`
- `http://`、`https://`

## 常见错误

- `400 Missing instance parameter. Use ?instance=<browser-id>.`
- `400 Invalid instance parameter.`
- `400 Invalid JSON body.`
- `400 Invalid proxy value.`
- `400 Proxy URL is too long.`
- `401 Unauthorized`
- `404 Instance not found.`
- `409 Instance already exists.`
- `502 Failed to ...`（容器启动/重启、注册表、CDP 上游失败）
- `503 Server access token is not configured.`

## 接口总览

## 1) 健康检查

### `GET /healthz`

- 鉴权：不需要
- 响应：`ok`

示例：

```bash
curl -sS https://container-web.nayrhit.workers.dev/healthz
```

## 2) 实例管理 CRUD

以下接口都需要 token。

## 2.1 列表

### `GET /api/instances?limit=<n>`

- Query：
  - `limit` 可选

响应示例：

```json
{
  "ok": true,
  "count": 1,
  "items": [
    {
      "instance": "demo-001",
      "proxy": null,
      "createdAt": "2026-03-07T00:00:00.000Z",
      "updatedAt": "2026-03-07T00:00:00.000Z",
      "endpoints": {
        "webVncUrl": "...",
        "cdpJsonUrl": "...",
        "cdpWebSocketUrl": "...",
        "initUrl": "..."
      }
    }
  ]
}
```

```bash
curl -sS "https://container-web.nayrhit.workers.dev/api/instances?limit=100" \
  -H "Authorization: Bearer <TOKEN>"
```

## 2.2 创建

### `POST /api/instances`

请求体：

```json
{
  "instance": "demo-001",
  "proxy": "ss://...",
  "autoStart": true
}
```

规则：

- `instance` 必填
- `proxy` 可选（`null` 或字符串）
- `autoStart` 可选，默认 `true`

行为：

- 写入注册表
- `autoStart=true` 时会销毁同名容器并重新启动
- 若创建后启动失败，会回滚删除注册表记录

响应（`201`）示例：

```json
{
  "ok": true,
  "item": {
    "instance": "demo-001",
    "proxy": "ss://...",
    "createdAt": "2026-03-07T00:00:00.000Z",
    "updatedAt": "2026-03-07T00:00:00.000Z"
  },
  "started": true,
  "endpoints": {
    "webVncUrl": "...",
    "cdpJsonUrl": "...",
    "cdpWebSocketUrl": "...",
    "initUrl": "..."
  }
}
```

```bash
curl -sS -X POST "https://container-web.nayrhit.workers.dev/api/instances" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"instance":"demo-001","proxy":null,"autoStart":true}'
```

## 2.3 查询单个实例

### `GET /api/instances/:instance`

响应示例：

```json
{
  "ok": true,
  "item": {
    "instance": "demo-001",
    "proxy": null,
    "createdAt": "2026-03-07T00:00:00.000Z",
    "updatedAt": "2026-03-07T00:00:00.000Z"
  },
  "endpoints": {
    "webVncUrl": "...",
    "cdpJsonUrl": "...",
    "cdpWebSocketUrl": "...",
    "initUrl": "..."
  }
}
```

```bash
curl -sS "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>"
```

## 2.4 更新

### `PUT /api/instances/:instance`

请求体：

```json
{
  "proxy": "trojan://...",
  "restart": true
}
```

规则：

- `proxy` 可选
  - 不传：沿用旧值
  - `null`：清空代理
- `restart` 可选，默认 `true`

行为：

- 更新注册表
- `restart=true` 时销毁并重启容器，使用更新后的代理

响应示例：

```json
{
  "ok": true,
  "item": {
    "instance": "demo-001",
    "proxy": "trojan://...",
    "createdAt": "2026-03-07T00:00:00.000Z",
    "updatedAt": "2026-03-07T00:10:00.000Z"
  },
  "restarted": true,
  "endpoints": {
    "webVncUrl": "...",
    "cdpJsonUrl": "...",
    "cdpWebSocketUrl": "...",
    "initUrl": "..."
  }
}
```

```bash
curl -sS -X PUT "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"proxy":"trojan://...","restart":true}'
```

## 2.5 删除

### `DELETE /api/instances/:instance`

行为：

- 删除注册表记录
- 尝试销毁容器（best-effort）

响应示例：

```json
{
  "ok": true,
  "deleted": true,
  "instance": "demo-001"
}
```

```bash
curl -sS -X DELETE "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>"
```

## 3) 初始化 / 启动实例

### `GET /init?instance=<id>&token=<token>[&proxy=<url-encoded-proxy>]`

行为：

- 校验 `instance`
- 读取可选 `proxy`
- 销毁同名容器后重新启动（应用当前代理设置）
- upsert 注册表记录
- 获取 CDP 元数据（`/json/version`）
- 返回 endpoints + cdp 信息

响应示例：

```json
{
  "ok": true,
  "instance": "demo-001",
  "proxyEnabled": true,
  "webVncUrl": "https://.../vnc.html?autoconnect=1&resize=remote&path=websockify%3Finstance%3Ddemo-001%26token%3D...&instance=demo-001&token=...",
  "cdpJsonUrl": "https://.../ws/json/version?instance=demo-001&token=...",
  "cdpWebSocketUrl": "wss://.../ws?instance=demo-001&token=...",
  "initUrl": "https://.../init?instance=demo-001&token=...",
  "cdp": {
    "Browser": "Chrome/...",
    "webSocketDebuggerUrl": "wss://.../ws?instance=demo-001&token=..."
  }
}
```

```bash
curl -sS "https://container-web.nayrhit.workers.dev/init?instance=demo-001&token=<TOKEN>&proxy=<ENCODED_PROXY>"
```

## 4) CDP 接口

以下接口都要求鉴权且需要有效 `instance`。

## 4.1 元数据 + 浏览器 WS 入口

### `ALL /ws?instance=<id>[&token=<token>]`

- HTTP 请求：
  - 返回 CDP 元数据 JSON
  - 将 `webSocketDebuggerUrl` 改写为 Worker 入口（`/ws?...`）
- WebSocket Upgrade 请求：
  - 代理到浏览器 DevTools WS 路径

HTTP 示例：

```bash
curl -sS "https://container-web.nayrhit.workers.dev/ws?instance=demo-001&token=<TOKEN>"
```

WS 示例：

```text
wss://container-web.nayrhit.workers.dev/ws?instance=demo-001&token=<TOKEN>
```

## 4.2 原始 CDP 路径透传

### `ALL /ws/*`

- 将路径透传到容器 CDP 端口
- 示例：
  - `/ws/json/version?instance=...&token=...`
  - `/ws/json/list?instance=...&token=...`

## 5) WebVNC / noVNC / 静态资源

### `ALL *`

- 其余路径统一代理到容器 noVNC 端口（`6080`）
- 推荐直接使用接口返回的 `webVncUrl` 打开

推荐入口格式：

```text
https://<domain>/vnc.html?autoconnect=1&resize=remote&path=websockify?instance=<id>&token=<token>&instance=<id>&token=<token>
```

在开启 token 鉴权时，不建议把 `/` 作为固定入口。

## 端到端快速示例

1. 创建并启动实例：

```bash
curl -sS -X POST "https://container-web.nayrhit.workers.dev/api/instances" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"instance":"demo-001","proxy":null,"autoStart":true}'
```

2. 浏览器打开返回的 `webVncUrl`。

3. 自动化工具使用返回的 `cdpWebSocketUrl` 连接。

## 文档更新清单

后续改 API 时，至少检查并同步更新以下内容：

- 路由路径 / 方法增删改
- Query / Header / Body 参数变化
- 响应结构或状态码变化
- 鉴权与 Cookie 行为变化
- URL 生成逻辑（`webVncUrl`、`cdpJsonUrl`、`cdpWebSocketUrl`、`initUrl`）
- noVNC / 静态资源 / CDP 代理语义变化
