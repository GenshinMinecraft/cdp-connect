# syntax=docker/dockerfile:1

FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
	&& apt-get install -y --no-install-recommends \
		bash \
		ca-certificates \
		curl \
		fonts-noto-cjk \
		fonts-wqy-zenhei \
		fluxbox \
		gnupg \
		locales \
		novnc \
		socat \
		websockify \
		x11vnc \
		xauth \
		xvfb \
	&& mkdir -p /etc/apt/keyrings \
	&& curl -fsSL https://dl.google.com/linux/linux_signing_key.pub | gpg --dearmor -o /etc/apt/keyrings/google-linux.gpg \
	&& echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/google-linux.gpg] https://dl.google.com/linux/chrome/deb/ stable main" > /etc/apt/sources.list.d/google-chrome.list \
	&& apt-get update \
	&& apt-get install -y --no-install-recommends google-chrome-stable \
	&& curl -fsSL https://sing-box.app/install.sh | sh \
	&& sed -i 's/^# *zh_CN.UTF-8 UTF-8/zh_CN.UTF-8 UTF-8/' /etc/locale.gen \
	&& locale-gen \
	&& ln -sf /usr/share/novnc/vnc.html /usr/share/novnc/index.html \
	&& rm -rf /var/lib/apt/lists/*

RUN cat <<'EOF' > /usr/local/bin/proxy-to-singbox.py
#!/usr/bin/env python3
import base64
import json
import re
import sys
from typing import Any, Dict, Optional
from urllib.parse import parse_qs, unquote, urlparse


def fail(msg: str) -> None:
    raise ValueError(msg)


def b64_decode(data: str) -> str:
    normalized = data.strip().replace("-", "+").replace("_", "/")
    normalized += "=" * ((4 - len(normalized) % 4) % 4)
    return base64.b64decode(normalized).decode("utf-8")


def first(params: Dict[str, list[str]], key: str) -> Optional[str]:
    values = params.get(key)
    if not values:
        return None
    return values[0]


def parse_allow_insecure(value: Optional[str]) -> bool:
    if value is None:
        return False
    return value.lower() in ("1", "true", "yes", "on")


def parse_transport(params: Dict[str, list[str]]) -> Optional[Dict[str, Any]]:
    transport = (first(params, "type") or first(params, "transport") or "").lower()
    if transport in ("", "tcp"):
        return None
    if transport in ("ws", "websocket"):
        result: Dict[str, Any] = {"type": "ws", "path": first(params, "path") or "/"}
        host = first(params, "host")
        if host:
            result["headers"] = {"Host": host}
        return result
    if transport in ("grpc", "gun"):
        service_name = (
            first(params, "serviceName")
            or first(params, "service_name")
            or first(params, "authority")
            or first(params, "path")
            or ""
        )
        if service_name.startswith("/"):
            service_name = service_name[1:]
        return {"type": "grpc", "service_name": service_name or "grpc"}
    if transport in ("httpupgrade", "http-upgrade"):
        result = {"type": "httpupgrade", "path": first(params, "path") or "/"}
        host = first(params, "host")
        if host:
            result["host"] = host
        return result
    if transport in ("h2", "http"):
        result = {"type": "http", "path": first(params, "path") or "/"}
        host = first(params, "host")
        if host:
            result["host"] = [host]
        return result
    fail(f"unsupported transport type: {transport}")


def parse_tls(params: Dict[str, list[str]], default_enabled: bool) -> Optional[Dict[str, Any]]:
    security = (first(params, "security") or "").lower()
    enabled = default_enabled or security in ("tls", "xtls", "reality")
    if not enabled:
        return None

    tls: Dict[str, Any] = {"enabled": True}
    server_name = first(params, "sni") or first(params, "peer") or first(params, "servername")
    if server_name:
        tls["server_name"] = server_name
    elif first(params, "host"):
        tls["server_name"] = first(params, "host")

    if parse_allow_insecure(first(params, "allowInsecure") or first(params, "insecure")):
        tls["insecure"] = True

    alpn = first(params, "alpn")
    if alpn:
        tls["alpn"] = [item for item in re.split(r"[,\s]+", alpn) if item]

    return tls


def add_common_outbound_fields(
    outbound: Dict[str, Any], params: Dict[str, list[str]], default_tls: bool
) -> Dict[str, Any]:
    network = (first(params, "network") or "tcp").lower()
    if network in ("tcp", "udp"):
        outbound["network"] = network

    tls = parse_tls(params, default_enabled=default_tls)
    if tls:
        outbound["tls"] = tls

    transport = parse_transport(params)
    if transport:
        outbound["transport"] = transport
    return outbound


def parse_trojan(raw: str) -> Dict[str, Any]:
    parsed = urlparse(raw)
    if not parsed.hostname or not parsed.port:
        fail("invalid trojan URL, missing host or port")
    password = unquote(parsed.username or "")
    if not password:
        fail("invalid trojan URL, missing password")

    params = parse_qs(parsed.query, keep_blank_values=True)
    outbound = {
        "type": "trojan",
        "tag": "proxy",
        "server": parsed.hostname,
        "server_port": parsed.port,
        "password": password,
    }
    return add_common_outbound_fields(outbound, params, default_tls=True)


def parse_vless(raw: str) -> Dict[str, Any]:
    parsed = urlparse(raw)
    if not parsed.hostname or not parsed.port:
        fail("invalid vless URL, missing host or port")
    uuid = unquote(parsed.username or "")
    if not uuid:
        fail("invalid vless URL, missing uuid")

    params = parse_qs(parsed.query, keep_blank_values=True)
    outbound = {
        "type": "vless",
        "tag": "proxy",
        "server": parsed.hostname,
        "server_port": parsed.port,
        "uuid": uuid,
    }
    flow = first(params, "flow")
    if flow:
        outbound["flow"] = flow
    return add_common_outbound_fields(outbound, params, default_tls=False)


def parse_vmess(raw: str) -> Dict[str, Any]:
    parsed = urlparse(raw)
    payload = parsed.netloc or parsed.path
    if not payload:
        fail("invalid vmess URL, missing payload")

    config = json.loads(b64_decode(payload))
    host = config.get("add")
    port = int(config.get("port", 0))
    uuid = config.get("id")
    if not host or not port or not uuid:
        fail("invalid vmess URL, missing add/port/id")

    outbound: Dict[str, Any] = {
        "type": "vmess",
        "tag": "proxy",
        "server": host,
        "server_port": port,
        "uuid": uuid,
        "security": config.get("scy") or config.get("security") or "auto",
        "alter_id": int(config.get("aid", 0) or 0),
    }

    net = (config.get("net") or "tcp").lower()
    if net in ("tcp", "udp"):
        outbound["network"] = net
    else:
        outbound["network"] = "tcp"

    tls = str(config.get("tls", "")).lower() in ("tls", "xtls")
    if tls:
        tls_cfg: Dict[str, Any] = {"enabled": True}
        sni = config.get("sni") or config.get("host")
        if sni:
            tls_cfg["server_name"] = sni
        outbound["tls"] = tls_cfg

    if net in ("ws", "websocket"):
        transport: Dict[str, Any] = {"type": "ws", "path": config.get("path") or "/"}
        if config.get("host"):
            transport["headers"] = {"Host": config["host"]}
        outbound["transport"] = transport
    elif net in ("grpc", "gun"):
        service_name = (config.get("path") or "").lstrip("/")
        outbound["transport"] = {"type": "grpc", "service_name": service_name or "grpc"}
    elif net in ("h2", "http"):
        transport = {"type": "http", "path": config.get("path") or "/"}
        if config.get("host"):
            transport["host"] = [config["host"]]
        outbound["transport"] = transport
    elif net in ("httpupgrade", "http-upgrade"):
        transport = {"type": "httpupgrade", "path": config.get("path") or "/"}
        if config.get("host"):
            transport["host"] = config["host"]
        outbound["transport"] = transport

    return outbound


def parse_shadowsocks(raw: str) -> Dict[str, Any]:
    parsed = urlparse(raw)
    if not parsed.hostname or not parsed.port:
        fail("invalid ss URL, missing host or port")

    method = None
    password = None
    if parsed.username and parsed.password:
        method = unquote(parsed.username)
        password = unquote(parsed.password)
    elif parsed.username:
        decoded = b64_decode(parsed.username)
        if ":" not in decoded:
            fail("invalid ss URL auth payload")
        method, password = decoded.split(":", 1)

    if not method or password is None:
        fail("invalid ss URL, missing method/password")

    outbound: Dict[str, Any] = {
        "type": "shadowsocks",
        "tag": "proxy",
        "server": parsed.hostname,
        "server_port": parsed.port,
        "method": method,
        "password": password,
    }

    params = parse_qs(parsed.query, keep_blank_values=True)
    plugin = first(params, "plugin")
    if plugin:
        parts = plugin.split(";")
        outbound["plugin"] = parts[0]
        if len(parts) > 1:
            outbound["plugin_opts"] = ";".join(parts[1:])
    return outbound


def parse_socks_or_http(raw: str, scheme: str) -> Dict[str, Any]:
    parsed = urlparse(raw)
    if not parsed.hostname or not parsed.port:
        fail(f"invalid {scheme} URL, missing host or port")

    if scheme in ("socks", "socks4", "socks4a", "socks5"):
        outbound: Dict[str, Any] = {
            "type": "socks",
            "tag": "proxy",
            "server": parsed.hostname,
            "server_port": parsed.port,
        }
        if scheme == "socks4":
            outbound["version"] = "4"
        elif scheme == "socks4a":
            outbound["version"] = "4a"
        else:
            outbound["version"] = "5"
    else:
        outbound = {
            "type": "http",
            "tag": "proxy",
            "server": parsed.hostname,
            "server_port": parsed.port,
        }
        if scheme == "https":
            outbound["tls"] = {"enabled": True}

    if parsed.username:
        outbound["username"] = unquote(parsed.username)
    if parsed.password:
        outbound["password"] = unquote(parsed.password)
    return outbound


def build_outbound(proxy_url: str) -> Dict[str, Any]:
    parsed = urlparse(proxy_url)
    scheme = parsed.scheme.lower()
    if scheme == "trojan":
        return parse_trojan(proxy_url)
    if scheme == "vless":
        return parse_vless(proxy_url)
    if scheme == "vmess":
        return parse_vmess(proxy_url)
    if scheme == "ss":
        return parse_shadowsocks(proxy_url)
    if scheme in ("socks", "socks4", "socks4a", "socks5", "http", "https"):
        return parse_socks_or_http(proxy_url, scheme)
    fail(f"unsupported proxy scheme: {scheme}")


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: proxy-to-singbox.py <proxy_url> <local_http_port>", file=sys.stderr)
        return 2

    proxy_url = sys.argv[1].strip()
    local_http_port = int(sys.argv[2])
    outbound = build_outbound(proxy_url)

    config = {
        "log": {"level": "info"},
        "inbounds": [
            {
                "type": "http",
                "tag": "http-in",
                "listen": "127.0.0.1",
                "listen_port": local_http_port,
            }
        ],
        "outbounds": [outbound, {"type": "direct", "tag": "direct"}],
        "route": {"final": "proxy"},
    }
    print(json.dumps(config, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except Exception as error:
        print(f"failed to build sing-box config: {error}", file=sys.stderr)
        raise SystemExit(1)
EOF
RUN chmod +x /usr/local/bin/proxy-to-singbox.py

RUN cat <<'EOF' > /usr/local/bin/start-browser.sh
#!/usr/bin/env bash
set -euo pipefail

export DISPLAY="${DISPLAY:-:99}"
SCREEN_WIDTH="${SCREEN_WIDTH:-1920}"
SCREEN_HEIGHT="${SCREEN_HEIGHT:-1080}"
SCREEN_DEPTH="${SCREEN_DEPTH:-24}"
VNC_PORT="${VNC_PORT:-5900}"
NOVNC_PORT="${NOVNC_PORT:-6080}"
CDP_PORT="${CDP_PORT:-9222}"
CHROME_CDP_PORT="${CHROME_CDP_PORT:-9223}"
CHROME_BIN="${CHROME_BIN:-/usr/bin/google-chrome}"
CHROME_ARGS="${CHROME_ARGS:-}"
CHROME_LANG="${CHROME_LANG:-zh-CN}"
PROXY_URL="${PROXY_URL:-}"
LOCAL_HTTP_PROXY_PORT="${LOCAL_HTTP_PROXY_PORT:-17890}"
SINGBOX_CONFIG_FILE="${SINGBOX_CONFIG_FILE:-/tmp/sing-box.json}"

cleanup() {
  pkill -P $$ || true
}
trap cleanup SIGINT SIGTERM

Xvfb "${DISPLAY}" -screen 0 "${SCREEN_WIDTH}x${SCREEN_HEIGHT}x${SCREEN_DEPTH}" -ac +extension RANDR &
fluxbox >/tmp/fluxbox.log 2>&1 &
x11vnc -display "${DISPLAY}" -rfbport "${VNC_PORT}" -forever -shared -nopw -listen 0.0.0.0 >/tmp/x11vnc.log 2>&1 &
websockify --web /usr/share/novnc "${NOVNC_PORT}" "127.0.0.1:${VNC_PORT}" >/tmp/websockify.log 2>&1 &
socat TCP-LISTEN:"${CDP_PORT}",fork,reuseaddr,bind=0.0.0.0 TCP:127.0.0.1:"${CHROME_CDP_PORT}" >/tmp/socat-cdp.log 2>&1 &

mkdir -p /tmp/chrome-user-data
read -r -a EXTRA_CHROME_ARGS <<< "${CHROME_ARGS}"

if [[ -n "${PROXY_URL}" ]]; then
  echo "Configuring outbound proxy from PROXY_URL"
  /usr/local/bin/proxy-to-singbox.py "${PROXY_URL}" "${LOCAL_HTTP_PROXY_PORT}" > "${SINGBOX_CONFIG_FILE}"
  sing-box run -c "${SINGBOX_CONFIG_FILE}" >/tmp/sing-box.log 2>&1 &

  for _ in $(seq 1 40); do
    if (echo >/dev/tcp/127.0.0.1/"${LOCAL_HTTP_PROXY_PORT}") >/dev/null 2>&1; then
      break
    fi
    sleep 0.25
  done
  if ! (echo >/dev/tcp/127.0.0.1/"${LOCAL_HTTP_PROXY_PORT}") >/dev/null 2>&1; then
    echo "Local HTTP proxy failed to start on 127.0.0.1:${LOCAL_HTTP_PROXY_PORT}"
    exit 1
  fi

  EXTRA_CHROME_ARGS+=("--proxy-server=http://127.0.0.1:${LOCAL_HTTP_PROXY_PORT}")
  EXTRA_CHROME_ARGS+=("--proxy-bypass-list=<-loopback>")
fi

"${CHROME_BIN}" \
  --no-sandbox \
  --disable-dev-shm-usage \
  --disable-gpu \
  --no-first-run \
  --no-default-browser-check \
  --lang="${CHROME_LANG}" \
  --window-size="${SCREEN_WIDTH},${SCREEN_HEIGHT}" \
  --remote-debugging-address=127.0.0.1 \
  --remote-debugging-port="${CHROME_CDP_PORT}" \
  --user-data-dir=/tmp/chrome-user-data \
  "${EXTRA_CHROME_ARGS[@]}" \
  about:blank >/tmp/chrome.log 2>&1 &

wait -n
EOF
RUN chmod +x /usr/local/bin/start-browser.sh

WORKDIR /workspace
ENV TERM=xterm-256color \
	DISPLAY=:99 \
	LANG=zh_CN.UTF-8 \
	LANGUAGE=zh_CN:zh \
	LC_ALL=zh_CN.UTF-8 \
	SCREEN_WIDTH=1920 \
	SCREEN_HEIGHT=1080 \
	SCREEN_DEPTH=24 \
	VNC_PORT=5900 \
	NOVNC_PORT=6080 \
	CDP_PORT=9222 \
	CHROME_CDP_PORT=9223 \
	CHROME_BIN=/usr/bin/google-chrome \
	CHROME_LANG=zh-CN \
	LOCAL_HTTP_PROXY_PORT=17890 \
	SINGBOX_CONFIG_FILE=/tmp/sing-box.json \
	PROXY_URL= \
	CHROME_ARGS=
EXPOSE 6080 5900 9222

CMD ["/usr/local/bin/start-browser.sh"]
