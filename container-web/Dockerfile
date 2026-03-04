# syntax=docker/dockerfile:1

FROM ubuntu:24.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update \
	&& apt-get install -y --no-install-recommends bash ca-certificates ttyd \
	&& rm -rf /var/lib/apt/lists/*

WORKDIR /workspace
ENV TERM=xterm-256color
EXPOSE 8080

CMD ["ttyd", "-W", "-p", "8080", "bash", "-l"]
