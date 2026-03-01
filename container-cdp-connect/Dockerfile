# syntax=docker/dockerfile:1

FROM debian:stable-slim

WORKDIR /app

COPY cdp-connect /app/cdp-connect

#RUN apt install ca-certificates

RUN chmod +x /app/cdp-connect

EXPOSE 8080

# 运行程序
CMD ["/app/cdp-connect"]
