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

COPY container-src/proxy-to-singbox.py /usr/local/bin/proxy-to-singbox.py
COPY container-src/start-browser.sh /usr/local/bin/start-browser.sh
RUN chmod +x /usr/local/bin/proxy-to-singbox.py /usr/local/bin/start-browser.sh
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
