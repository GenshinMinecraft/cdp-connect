# API Documentation

This document describes the current HTTP/WebSocket API behavior implemented in `src/index.ts`.

## Maintenance Rule

- Any change to routes, request parameters, response fields, auth behavior, status codes, cookie names, or URL formats in `src/index.ts` must be reflected in this file in the same change set.
- Keep `API.md` and `API_CN.md` in sync. Any API change must update both documents in the same change set.

## Base URL

- Production example: `https://container-web.nayrhit.workers.dev`
- Local dev example: `http://127.0.0.1:8787`

## Authentication

All routes are protected except `GET /healthz`.

### Server-side token

- Secret/binding key: `ACCESS_TOKEN`
- If `ACCESS_TOKEN` is not configured, protected routes return `503` with:
  - `Server access token is not configured.`

### Accepted client token sources

The server checks token in this order:

1. `Authorization: Bearer <token>` header
2. Query parameter `token`
3. Same-origin `Referer` query parameter `token` (fallback for noVNC static fetch race)
4. Cookie `browser_auth_token`

If token is invalid/missing:

- Default: `401 Unauthorized`
- `WWW-Authenticate: Bearer`

### noVNC static resource auth fallback

For noVNC static assets, if token is missing but there is a valid instance context, request is allowed:

- Paths: `/vnc.html`, `/vnc_lite.html`, `/favicon.ico`, `/app/*`, `/core/*`, `/vendor/*`
- Valid instance context means instance exists in query or `browser_instance` cookie and matches regex.

WebSocket/control endpoints still require normal token validation.

## Cookies

Two HttpOnly cookies are set by server on non-WS responses:

1. `browser_instance`
2. `browser_auth_token`

Attributes:

- `Path=/`
- `HttpOnly`
- `SameSite=Lax`
- `Secure` on HTTPS

## Instance Rules

- Required format regex:
  - `^[a-zA-Z0-9][a-zA-Z0-9._:-]{0,127}$`

## Proxy Parameter Rules

- Field/query name: `proxy`
- Max length: `4096`
- For `/init`, proxy is read from raw query parsing to preserve special characters.
- Typical usage must URL-encode the proxy value.

Supported proxy schemes (from runtime converter in Docker image):

- `trojan://`
- `vless://`
- `vmess://`
- `ss://`
- `socks://`, `socks4://`, `socks4a://`, `socks5://`
- `http://`, `https://`

## Common Response Errors

- `400 Missing instance parameter. Use ?instance=<browser-id>.`
- `400 Invalid instance parameter.`
- `400 Invalid JSON body.`
- `400 Invalid proxy value.`
- `400 Proxy URL is too long.`
- `401 Unauthorized`
- `404 Instance not found.`
- `409 Instance already exists.`
- `502 Failed to ...` (container start/restart/registry/CDP upstream failures)
- `503 Server access token is not configured.`

## API Endpoints

## 1) Health Check

### `GET /healthz`

- Auth: not required
- Response: `ok`

Example:

```bash
curl -sS https://container-web.nayrhit.workers.dev/healthz
```

## 2) Instance Management CRUD

All below endpoints require auth token.

## 2.1 List instances

### `GET /api/instances?limit=<n>`

- Query:
  - `limit` optional
- Response:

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

Example:

```bash
curl -sS "https://container-web.nayrhit.workers.dev/api/instances?limit=100" \
  -H "Authorization: Bearer <TOKEN>"
```

## 2.2 Create instance

### `POST /api/instances`

Request body:

```json
{
  "instance": "demo-001",
  "proxy": "ss://...",
  "autoStart": true
}
```

Rules:

- `instance` required
- `proxy` optional (`null`/string)
- `autoStart` optional, default `true`

Behavior:

- Writes registry record
- If `autoStart=true`, destroys same-name container (if exists) then starts a new one
- On start failure after create, registry record is rolled back (deleted)

Response (`201`):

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

Example:

```bash
curl -sS -X POST "https://container-web.nayrhit.workers.dev/api/instances" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"instance":"demo-001","proxy":null,"autoStart":true}'
```

## 2.3 Get instance

### `GET /api/instances/:instance`

Response:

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

Example:

```bash
curl -sS "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>"
```

## 2.4 Update instance

### `PUT /api/instances/:instance`

Request body:

```json
{
  "proxy": "trojan://...",
  "restart": true
}
```

Rules:

- `proxy` optional
  - omitted: keep existing proxy
  - `null`: clear proxy
- `restart` optional, default `true`

Behavior:

- Updates registry record
- If `restart=true`, destroys and restarts container using updated proxy

Response:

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

Example:

```bash
curl -sS -X PUT "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"proxy":"trojan://...","restart":true}'
```

## 2.5 Delete instance

### `DELETE /api/instances/:instance`

Behavior:

- Deletes registry record
- Destroys container best-effort

Response:

```json
{
  "ok": true,
  "deleted": true,
  "instance": "demo-001"
}
```

Example:

```bash
curl -sS -X DELETE "https://container-web.nayrhit.workers.dev/api/instances/demo-001" \
  -H "Authorization: Bearer <TOKEN>"
```

## 3) Initialize/Start Instance

### `GET /init?instance=<id>&token=<token>[&proxy=<url-encoded-proxy>]`

Behavior:

- Validates `instance`
- Reads optional `proxy`
- Destroys same-name container then starts with current proxy settings
- Upserts registry record
- Fetches CDP metadata (`/json/version`)
- Returns generated endpoints and CDP payload

Response example:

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

Example:

```bash
curl -sS "https://container-web.nayrhit.workers.dev/init?instance=demo-001&token=<TOKEN>&proxy=<ENCODED_PROXY>"
```

## 4) CDP Endpoints

All endpoints below require auth and valid instance context.

## 4.1 Metadata + browser WS entrance

### `ALL /ws?instance=<id>[&token=<token>]`

- HTTP request:
  - Returns CDP metadata JSON
  - Rewrites `webSocketDebuggerUrl` to worker endpoint (`/ws?...`)
- WebSocket Upgrade request:
  - Bridges to browser DevTools WS path

Example (HTTP metadata):

```bash
curl -sS "https://container-web.nayrhit.workers.dev/ws?instance=demo-001&token=<TOKEN>"
```

Example (WS):

```text
wss://container-web.nayrhit.workers.dev/ws?instance=demo-001&token=<TOKEN>
```

## 4.2 Raw CDP path proxy

### `ALL /ws/*`

- Proxies to the same path under container CDP port
- Example:
  - `/ws/json/version?instance=...&token=...`
  - `/ws/json/list?instance=...&token=...`

## 5) WebVNC + noVNC + static resources

### `ALL *`

- Proxies all remaining paths to container noVNC port (`6080`)
- Typical entrypoint should use `webVncUrl` returned by API

Recommended entry URL format:

```text
https://<domain>/vnc.html?autoconnect=1&resize=remote&path=websockify?instance=<id>&token=<token>&instance=<id>&token=<token>
```

Do not use plain `/` as your canonical entry when token auth is enabled.

## End-to-End Quick Start

1. Create/start instance:

```bash
curl -sS -X POST "https://container-web.nayrhit.workers.dev/api/instances" \
  -H "Authorization: Bearer <TOKEN>" \
  -H "Content-Type: application/json" \
  -d '{"instance":"demo-001","proxy":null,"autoStart":true}'
```

2. Open returned `webVncUrl` in browser.

3. Connect CDP using returned `cdpWebSocketUrl`.

## Documentation Update Checklist

When changing API behavior, update this file for:

- Route path/method additions, removals, or renames
- Query/header/body parameter changes
- Response schema or status code changes
- Auth and cookie behavior changes
- URL generation logic (`webVncUrl`, `cdpJsonUrl`, `cdpWebSocketUrl`, `initUrl`)
- noVNC/static/CDP proxy semantics
