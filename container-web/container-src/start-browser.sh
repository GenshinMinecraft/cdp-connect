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

PIDS=()

disable_ipv6_stack() {
  # Best-effort kernel-level IPv6 disable inside container namespace.
  for key in \
    /proc/sys/net/ipv6/conf/all/disable_ipv6 \
    /proc/sys/net/ipv6/conf/default/disable_ipv6 \
    /proc/sys/net/ipv6/conf/lo/disable_ipv6; do
    if [[ -w "${key}" ]]; then
      echo 1 > "${key}" || true
    fi
  done
}

cleanup() {
  for pid in "${PIDS[@]:-}"; do
    if kill -0 "${pid}" >/dev/null 2>&1; then
      kill "${pid}" >/dev/null 2>&1 || true
    fi
  done
  pkill -P $$ || true
}
on_term() {
  cleanup
  exit 0
}

trap cleanup EXIT
trap on_term SIGINT SIGTERM

disable_ipv6_stack

start_supervised() {
  local name="$1"
  local log_file="$2"
  shift 2

  (
    while true; do
      echo "[${name}] starting" >>"${log_file}"
      set +e
      "$@" >>"${log_file}" 2>&1
      local exit_code=$?
      set -e
      echo "[${name}] exited with code ${exit_code}, restarting in 1s" >>"${log_file}"
      sleep 1
    done
  ) &
  PIDS+=("$!")
}

start_supervised "xvfb" "/tmp/xvfb.log" \
  Xvfb "${DISPLAY}" -screen 0 "${SCREEN_WIDTH}x${SCREEN_HEIGHT}x${SCREEN_DEPTH}" -ac +extension RANDR
start_supervised "fluxbox" "/tmp/fluxbox.log" fluxbox
start_supervised "x11vnc" "/tmp/x11vnc.log" \
  x11vnc -display "${DISPLAY}" -rfbport "${VNC_PORT}" -forever -shared -nopw -listen 0.0.0.0
start_supervised "websockify" "/tmp/websockify.log" \
  websockify --web /usr/share/novnc "${NOVNC_PORT}" "127.0.0.1:${VNC_PORT}"
start_supervised "socat-cdp" "/tmp/socat-cdp.log" \
  socat "TCP-LISTEN:${CDP_PORT},fork,reuseaddr,bind=0.0.0.0" "TCP:127.0.0.1:${CHROME_CDP_PORT}"

mkdir -p /tmp/chrome-user-data
EXTRA_CHROME_ARGS=()
if [[ -n "${CHROME_ARGS}" ]]; then
  read -r -a EXTRA_CHROME_ARGS <<< "${CHROME_ARGS}"
fi

# Force-disable IPv6 for Chrome regardless of incoming CHROME_ARGS.
FILTERED_CHROME_ARGS=()
for arg in "${EXTRA_CHROME_ARGS[@]}"; do
  if [[ "${arg}" == "--enable-ipv6" ]]; then
    continue
  fi
  FILTERED_CHROME_ARGS+=("${arg}")
done
EXTRA_CHROME_ARGS=("${FILTERED_CHROME_ARGS[@]}")
EXTRA_CHROME_ARGS+=("--disable-ipv6")

if [[ -n "${PROXY_URL}" ]]; then
  echo "Configuring outbound proxy from PROXY_URL"
  /usr/local/bin/proxy-to-singbox.py "${PROXY_URL}" "${LOCAL_HTTP_PROXY_PORT}" > "${SINGBOX_CONFIG_FILE}"
  start_supervised "sing-box" "/tmp/sing-box.log" sing-box run -c "${SINGBOX_CONFIG_FILE}"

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

while true; do
  echo "[chrome] starting" >>/tmp/chrome.log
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
    about:blank >>/tmp/chrome.log 2>&1 &

  CHROME_PID=$!
  set +e
  wait "${CHROME_PID}"
  CHROME_EXIT=$?
  set -e
  echo "[chrome] exited with code ${CHROME_EXIT}, restarting in 1s" >>/tmp/chrome.log
  sleep 1
done
