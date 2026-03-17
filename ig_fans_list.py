#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""抓取 Instagram 粉丝列表并导出 Excel（中文列名）。"""

from __future__ import annotations

import argparse
import concurrent.futures
import csv
import json
import os
import sys
import time
from typing import Any, Dict, List, Optional

try:
    import requests
except ImportError as exc:  # pragma: no cover
    raise SystemExit("缺少依赖 requests，请先执行: pip install requests openpyxl") from exc

try:
    from openpyxl import Workbook
except ImportError as exc:  # pragma: no cover
    raise SystemExit("缺少依赖 openpyxl，请先执行: pip install requests openpyxl") from exc


if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")


IG_API_ENDPOINT_TEMPLATE = "https://www.instagram.com/api/v1/friendships/{target_user_id}/followers/"
PROFILE_API_URL = "http://127.0.0.1:7080/ig/profile"
FACE_API_URL = "http://127.0.0.1:7080/facepp/detect"

DEFAULT_COOKIE = (
    "mid=aSZtqAALAAEWZXtlOTBWmZ0Ed375; "
    "datr=4PWqaf8N1HPYlklEmFLFYD1x; "
    "ig_did=F2BCAD10-12F5-4CD5-8914-F9DBD9D142AA; "
    "ps_l=1; "
    "ps_n=1; "
    "ig_nrcb=1; "
    "csrftoken=x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ; "
    "ds_user_id=44517775538; "
    "dpr=1.5; "
    "sessionid=44517775538%3ABbYglQ3y7b4kUk%3A24%3AAYivU6bSsjineiMlZul3-W0ydz56utrBZQhS3ZDcgA; "
    "wd=426x898; "
    "rur=\"EAG\\05444517775538\\0541804864367:01fe8b2bf65ce42725bd0cdd332b001dd7277df644b7ef29cf20035ec9ecc169ef4b76c2\""
)

HEADER_TEMPLATE = {
    "accept": "*/*",
    "accept-language": "zh-CN,zh;q=0.9",
    "cache-control": "no-cache",
    "dnt": "1",
    "pragma": "no-cache",
    "priority": "u=1, i",
    "sec-ch-prefers-color-scheme": "dark",
    "sec-ch-ua": '"Not:A-Brand";v="99", "Google Chrome";v="145", "Chromium";v="145"',
    "sec-ch-ua-full-version-list": '"Not:A-Brand";v="99.0.0.0", "Google Chrome";v="145.0.7632.160", "Chromium";v="145.0.7632.160"',
    "sec-ch-ua-mobile": "?0",
    "sec-ch-ua-model": '""',
    "sec-ch-ua-platform": '"Windows"',
    "sec-ch-ua-platform-version": '"19.0.0"',
    "sec-fetch-dest": "empty",
    "sec-fetch-mode": "cors",
    "sec-fetch-site": "same-origin",
    "user-agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36",
    "x-asbd-id": "359341",
    "x-csrftoken": "x6bdgfU74vPSe4qGghnemJvd6HSLOxRJ",
    "x-ig-app-id": "936619743392459",
    "x-ig-www-claim": "hmac.AR29G9uQ60w49nue_2ypAhKTVcADRLBjeklVhnV33nCrAXtw",
    "x-requested-with": "XMLHttpRequest",
    "x-web-session-id": "7phx1k:rahltx:0urytd",
    "cookie": DEFAULT_COOKIE,
}

CN_MAP = {
    "__page": "来源页码",
    "__request_count": "请求count",
    "__request_max_id": "请求max_id",
    "__profile_error": "资料请求错误",
    "__face_error": "人脸请求错误",
    "id": "用户ID",
    "pk": "主键ID",
    "pk_id": "主键ID字符串",
    "strong_id__": "强ID",
    "fbid_v2": "Facebook ID",
    "username": "用户名",
    "full_name": "全名",
    "is_private": "是否私密账号",
    "is_verified": "是否认证",
    "profile_pic_url": "头像链接",
    "profile_pic_id": "头像ID",
    "third_party_downloads_enabled": "允许第三方下载",
    "has_anonymous_profile_picture": "是否匿名头像",
    "latest_reel_media": "最近Reel时间戳",
    "account_badges": "账号徽章",
}

EXPORT_COLUMNS = [
    ("__export_user_id", "用户ID"),
    ("__export_username", "用户名"),
    ("__export_full_name", "全名"),
    ("__export_is_private", "是否私密账号"),
    ("__export_profile_is_private", "资料_是否私密账号"),
    ("__export_has_anonymous_profile_picture", "是否匿名头像"),
    ("__export_strong_id", "强ID"),
    ("__export_profile_pic_url", "资料_pic_url"),
    ("__export_profile_follower_count", "资料_follower_count"),
    ("__export_profile_following_count", "资料_following_count"),
    ("__export_profile_media_count", "资料_media_count"),
    ("__export_profile_biography", "资料_biography"),
    ("__export_face_found", "人脸_found"),
    ("__export_face_gender", "人脸_男女"),
    ("__export_face_age", "人脸_年龄"),
]

LIVE_EXTRA_COLUMNS = [
    ("__page", "来源页码"),
    ("__request_count", "请求count"),
    ("__request_max_id", "请求max_id"),
    ("__live_profile_status", "资料状态"),
    ("__live_face_status", "人脸状态"),
]

PROFILE_COMPLETION_KEYS = (
    "profile_id",
    "profile_pk",
    "profile_username",
    "profile_profile_pic_url",
    "profile_follower_count",
    "profile_following_count",
    "profile_media_count",
)


def build_headers(referer_username: str) -> Dict[str, str]:
    headers = dict(HEADER_TEMPLATE)
    clean = referer_username.strip().lstrip("@")
    if clean:
        headers["referer"] = f"https://www.instagram.com/{clean}/followers/"
    else:
        headers["referer"] = "https://www.instagram.com/"
    return headers


def fetch_page(
    session: requests.Session,
    target_user_id: str,
    page: int,
    count: int,
    max_id: str,
    headers: Dict[str, str],
) -> Dict[str, Any]:
    url = IG_API_ENDPOINT_TEMPLATE.format(target_user_id=target_user_id)
    params = {
        "count": str(count),
        "max_id": max_id,
        "search_surface": "follow_list_page",
    }

    resp = session.get(url, params=params, headers=headers, timeout=30)
    body = resp.text

    if resp.status_code != 200:
        raise RuntimeError(f"第 {page} 页请求失败: HTTP {resp.status_code}, body={body[:400]}")

    data = resp.json()
    if data.get("status") != "ok":
        raise RuntimeError(
            "第 {page} 页返回失败: status={status}, message={message}, require_login={require_login}".format(
                page=page,
                status=data.get("status"),
                message=data.get("message"),
                require_login=data.get("require_login"),
            )
        )
    return data


def resolve_request_count(max_id: str, numeric_count: int, cursor_count: int) -> int:
    return cursor_count if "|" in str(max_id) else numeric_count


def normalize_value(value: Any) -> Any:
    if isinstance(value, bool):
        return "是" if value else "否"
    if isinstance(value, (dict, list)):
        return json.dumps(value, ensure_ascii=False)
    return value


def pick_value(row: Dict[str, Any], *keys: str) -> Any:
    for key in keys:
        if key not in row:
            continue
        value = row.get(key)
        if value is None:
            continue
        if isinstance(value, str) and not value.strip():
            continue
        return value
    return ""


class ProgressBar:
    def __init__(self, total: int, label: str, width: int = 28) -> None:
        self.total = max(1, total)
        self.label = label
        self.width = max(10, width)
        self.current = 0

    def update(self, current: int, extra: str = "") -> None:
        self.current = max(0, min(current, self.total))
        ratio = self.current / self.total
        filled = int(self.width * ratio)
        bar = "#" * filled + "-" * (self.width - filled)
        line = f"\r{self.label} [{bar}] {self.current}/{self.total}"
        if extra:
            line += f" {extra}"
        sys.stdout.write(line)
        sys.stdout.flush()

    def finish(self, extra: str = "") -> None:
        self.update(self.total, extra)
        sys.stdout.write("\n")
        sys.stdout.flush()


def flatten_profile_user(profile_user: Dict[str, Any]) -> Dict[str, Any]:
    return {f"profile_{key}": value for key, value in profile_user.items()}


def flatten_nested(prefix: str, value: Any) -> Dict[str, Any]:
    if isinstance(value, dict):
        flattened: Dict[str, Any] = {}
        for key, sub_value in value.items():
            next_prefix = f"{prefix}_{key}" if prefix else key
            flattened.update(flatten_nested(next_prefix, sub_value))
        return flattened

    if isinstance(value, list):
        return {prefix: value}

    return {prefix: value}


def fetch_profile_via_api(
    profile_api_url: str,
    user_id: str,
    referer_username: str,
    timeout: float,
) -> Dict[str, Any]:
    params = {"id": user_id}
    clean = referer_username.strip().lstrip("@")
    if clean:
        params["referer_username"] = clean

    resp = requests.get(profile_api_url, params=params, timeout=timeout)
    body = resp.text
    if resp.status_code != 200:
        raise RuntimeError(f"profile API HTTP {resp.status_code}, body={body[:400]}")

    payload = resp.json()
    if not payload.get("ok"):
        raise RuntimeError(f"profile API 返回失败: {payload.get('error') or body[:400]}")

    user = (((payload.get("payload") or {}).get("data") or {}).get("user") or {})
    if not isinstance(user, dict):
        raise RuntimeError("profile API 返回缺少 payload.data.user")
    return flatten_profile_user(user)


def pick_avatar_url(row: Dict[str, Any]) -> str:
    for key in ("profile_profile_pic_url", "profile_pic_url"):
        value = str(row.get(key) or "").strip()
        if value:
            return value
    return ""


def fetch_face_via_api(
    face_api_url: str,
    image_url: str,
    timeout: float,
) -> Dict[str, Any]:
    resp = requests.post(face_api_url, json={"image_url": image_url}, timeout=timeout)
    body = resp.text
    if resp.status_code != 200:
        raise RuntimeError(f"face API HTTP {resp.status_code}, body={body[:400]}")

    payload = resp.json()
    if not payload.get("ok"):
        raise RuntimeError(f"face API 返回失败: {payload.get('error') or body[:400]}")

    result = {
        "face_found": bool(payload.get("face_found", False)),
        "face_count": payload.get("face_count", 0),
        "face_image_url": payload.get("image_url", image_url),
    }

    primary_face = payload.get("primary_face")
    if isinstance(primary_face, dict):
        result.update(flatten_nested("face_primary", primary_face))

    face_payload = payload.get("payload")
    if isinstance(face_payload, dict):
        for field in ("request_id", "time_used", "image_id"):
            if field in face_payload:
                result[f"face_{field}"] = face_payload.get(field)

    return result


def enrich_rows_with_profiles(
    rows: List[Dict[str, Any]],
    profile_api_url: str,
    referer_username: str,
    threads: int,
    timeout: float,
    reporter: Optional[LiveReporter] = None,
) -> None:
    if not rows:
        return

    max_workers = max(1, min(threads, len(rows)))
    print(f"开始并发补充 profile 数据: rows={len(rows)}, threads={max_workers}")
    progress = ProgressBar(len(rows), "Profile")

    with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
        future_to_index = {}
        skipped = 0
        for index, row in enumerate(rows):
            user_id = str(row.get("id") or row.get("pk") or "").strip()
            if not user_id:
                row["__profile_error"] = "缺少用户ID"
                if reporter:
                    reporter.log("profile", row, "资料状态=跳过: 缺少用户ID")
                skipped += 1
                continue
            future = executor.submit(
                fetch_profile_via_api,
                profile_api_url,
                user_id,
                referer_username,
                timeout,
            )
            future_to_index[future] = index

        completed = 0
        total = len(future_to_index)
        progress.update(skipped, f"已跳过 {skipped} 条")
        for future in concurrent.futures.as_completed(future_to_index):
            index = future_to_index[future]
            row = rows[index]
            completed += 1
            try:
                row.update(future.result())
            except Exception as exc:  # pragma: no cover
                row["__profile_error"] = str(exc)

            if reporter:
                reporter.log("profile", row, f"资料状态={build_profile_status(row)}")
                reporter.snapshot(rows)
            progress.update(
                completed + skipped,
                f"成功/失败: {completed}/{total}",
            )

    progress.finish("profile 补充完成")
    if reporter:
        reporter.snapshot(rows, force=True)


def enrich_rows_with_faces(
    rows: List[Dict[str, Any]],
    face_api_url: str,
    threads: int,
    timeout: float,
    reporter: Optional[LiveReporter] = None,
) -> None:
    if not rows:
        return

    max_workers = max(1, min(threads, len(rows)))
    print(f"开始并发补充 face 数据: rows={len(rows)}, threads={max_workers}")
    progress = ProgressBar(len(rows), "Face")

    with concurrent.futures.ThreadPoolExecutor(max_workers=max_workers) as executor:
        future_to_index = {}
        skipped = 0
        for index, row in enumerate(rows):
            image_url = pick_avatar_url(row)
            if not image_url:
                row["__face_error"] = "缺少头像链接"
                if reporter:
                    reporter.log("face", row, "人脸状态=跳过: 缺少头像链接")
                skipped += 1
                continue
            future = executor.submit(fetch_face_via_api, face_api_url, image_url, timeout)
            future_to_index[future] = index

        completed = 0
        total = len(future_to_index)
        progress.update(skipped, f"已跳过 {skipped} 条")
        for future in concurrent.futures.as_completed(future_to_index):
            index = future_to_index[future]
            row = rows[index]
            completed += 1
            try:
                row.update(future.result())
            except Exception as exc:  # pragma: no cover
                row["__face_error"] = str(exc)

            if reporter:
                reporter.log("face", row, f"人脸状态={build_face_status(row)}")
                reporter.snapshot(rows)
            progress.update(
                completed + skipped,
                f"成功/失败: {completed}/{total}",
            )

    progress.finish("face 补充完成")
    if reporter:
        reporter.snapshot(rows, force=True)


def build_columns() -> List[str]:
    return [field for field, _label in EXPORT_COLUMNS]


def build_export_row(row: Dict[str, Any]) -> Dict[str, Any]:
    return {
        "__export_user_id": pick_value(row, "id", "pk"),
        "__export_username": pick_value(row, "username", "profile_username"),
        "__export_is_private": pick_value(row, "is_private"),
        "__export_profile_pic_url": pick_value(
            row,
            "profile_profile_pic_url",
            "profile_pic_url",
        ),
        "__export_profile_follower_count": pick_value(row, "profile_follower_count"),
        "__export_profile_following_count": pick_value(row, "profile_following_count"),
        "__export_profile_media_count": pick_value(row, "profile_media_count"),
        "__export_full_name": pick_value(row, "full_name", "profile_full_name"),
        "__export_profile_biography": pick_value(row, "profile_biography"),
        "__export_profile_is_private": pick_value(row, "profile_is_private"),
        "__export_face_found": pick_value(row, "face_found"),
        "__export_face_gender": pick_value(row, "face_primary_attributes_gender_value"),
        "__export_face_age": pick_value(row, "face_primary_attributes_age_value"),
        "__export_has_anonymous_profile_picture": pick_value(
            row,
            "has_anonymous_profile_picture",
        ),
        "__export_strong_id": pick_value(row, "strong_id__"),
    }


def build_profile_status(row: Dict[str, Any]) -> str:
    if row.get("__profile_error"):
        return f"失败: {row['__profile_error']}"
    if any(pick_value(row, key) != "" for key in PROFILE_COMPLETION_KEYS):
        return "完成"
    user_id = str(row.get("id") or row.get("pk") or "").strip()
    return "待处理" if user_id else "跳过: 缺少用户ID"


def build_face_status(row: Dict[str, Any]) -> str:
    if row.get("__face_error"):
        return f"失败: {row['__face_error']}"
    if "face_found" in row:
        return "完成"
    image_url = pick_avatar_url(row)
    return "待处理" if image_url else "跳过: 缺少头像链接"


def build_live_row(row: Dict[str, Any]) -> Dict[str, Any]:
    live_row = build_export_row(row)
    live_row["__page"] = row.get("__page", "")
    live_row["__request_count"] = row.get("__request_count", "")
    live_row["__request_max_id"] = row.get("__request_max_id", "")
    live_row["__live_profile_status"] = build_profile_status(row)
    live_row["__live_face_status"] = build_face_status(row)
    return live_row


def to_cn_header(field: str) -> str:
    for export_field, export_label in EXPORT_COLUMNS:
        if field == export_field:
            return export_label
    for live_field, live_label in LIVE_EXTRA_COLUMNS:
        if field == live_field:
            return live_label
    return CN_MAP.get(field, f"字段_{field}")


class LiveReporter:
    def __init__(self, output_path: str, console_mode: str, snapshot_interval: float) -> None:
        self.output_path = output_path.strip()
        self.console_mode = console_mode
        self.snapshot_interval = max(0.1, snapshot_interval)
        self.last_snapshot_at = 0.0

    def enabled(self) -> bool:
        return bool(self.output_path)

    def should_print(self, stage: str) -> bool:
        if self.console_mode == "off":
            return False
        if self.console_mode == "all":
            return True
        return self.console_mode == "followers" and stage == "followers"

    def log(self, stage: str, row: Dict[str, Any], note: str = "") -> None:
        if not self.should_print(stage):
            return

        parts = [
            f"[{stage}]",
            f"page={row.get('__page', '-')}",
            f"id={pick_value(row, 'id', 'pk') or '-'}",
            f"username={pick_value(row, 'username', 'profile_username') or '-'}",
        ]
        if note:
            parts.append(note)
        print(" ".join(parts))

    def snapshot(self, rows: List[Dict[str, Any]], force: bool = False) -> None:
        if not self.enabled():
            return

        now = time.time()
        if not force and now - self.last_snapshot_at < self.snapshot_interval:
            return

        final_path = self.output_path
        if not os.path.splitext(final_path)[1]:
            final_path = f"{final_path}.csv"
        output_dir = os.path.dirname(os.path.abspath(final_path))
        if output_dir:
            os.makedirs(output_dir, exist_ok=True)

        temp_path = f"{final_path}.tmp"
        columns = build_columns() + [field for field, _label in LIVE_EXTRA_COLUMNS]
        with open(temp_path, "w", newline="", encoding="utf-8-sig") as fh:
            writer = csv.writer(fh)
            writer.writerow([to_cn_header(col) for col in columns])
            for row in rows:
                live_row = build_live_row(row)
                writer.writerow([normalize_value(live_row.get(col)) for col in columns])

        os.replace(temp_path, final_path)
        self.last_snapshot_at = now


def write_excel(rows: List[Dict[str, Any]], output: str) -> str:
    wb = Workbook()
    ws = wb.active
    ws.title = "粉丝列表"

    columns = build_columns()
    ws.append([to_cn_header(col) for col in columns])
    for row in rows:
        export_row = build_export_row(row)
        ws.append([normalize_value(export_row.get(col)) for col in columns])

    map_sheet = wb.create_sheet("字段映射")
    map_sheet.append(["英文字段", "中文列名"])
    for col in columns:
        map_sheet.append([col, to_cn_header(col)])

    final_path = output
    if not os.path.splitext(final_path)[1]:
        final_path = f"{final_path}.xlsx"
    output_dir = os.path.dirname(os.path.abspath(final_path))
    if output_dir:
        os.makedirs(output_dir, exist_ok=True)

    try:
        wb.save(final_path)
        return final_path
    except PermissionError:
        base, ext = os.path.splitext(final_path)
        ts = time.strftime("%Y%m%d_%H%M%S")
        fallback = f"{base}_{ts}{ext or '.xlsx'}"
        wb.save(fallback)
        print(f"目标文件被占用，已自动写入新文件: {fallback}")
        return fallback


def main() -> int:
    parser = argparse.ArgumentParser(description="抓取 Instagram 前 N 页粉丝并导出 Excel")
    parser.add_argument("--target-user-id", default="1156409790", help="目标账号数字用户ID")
    parser.add_argument("--referer-username", default="ikai1013", help="Referer 使用的用户名")
    parser.add_argument("--pages", type=int, default=20, help="抓取页数，默认 20")
    parser.add_argument("--count", type=int, default=25, help="第一页 count，默认 25")
    parser.add_argument("--cursor-count", type=int, default=12, help="游标分页阶段的 count，默认 12")
    parser.add_argument("--start-max-id", default="", help="起始 max_id，默认等于 count")
    parser.add_argument("--x-ig-www-claim", default="", help="可选，覆盖 x-ig-www-claim")
    parser.add_argument("--x-web-session-id", default="", help="可选，覆盖 x-web-session-id")
    parser.add_argument("--cookie", default="", help="可选，覆盖 Cookie")
    parser.add_argument("--profile-api-url", default=PROFILE_API_URL, help="本地 profile API 地址")
    parser.add_argument("--profile-threads", type=int, default=12, help="profile 并发线程数")
    parser.add_argument("--profile-timeout", type=float, default=20.0, help="profile 请求超时秒数")
    parser.add_argument("--face-api-url", default=FACE_API_URL, help="本地 face API 地址")
    parser.add_argument("--face-threads", type=int, default=8, help="face 并发线程数")
    parser.add_argument("--face-timeout", type=float, default=25.0, help="face 请求超时秒数")
    parser.add_argument(
        "--live-output",
        default="ig_fans_live.csv",
        help="实时列表 CSV 路径，留空则不生成",
    )
    parser.add_argument(
        "--live-console",
        choices=["off", "followers", "all"],
        default="followers",
        help="终端实时打印级别: off/followers/all",
    )
    parser.add_argument(
        "--live-interval",
        type=float,
        default=1.5,
        help="实时列表最小刷新间隔秒数",
    )
    parser.add_argument("--sleep", type=float, default=0.2, help="每页间隔秒数")
    parser.add_argument("--output", default="ig_fans_list.xlsx", help="输出文件名")
    args = parser.parse_args()

    if args.pages <= 0:
        raise SystemExit("pages 必须大于 0")
    if args.count <= 0:
        raise SystemExit("count 必须大于 0")
    if args.cursor_count <= 0:
        raise SystemExit("cursor-count 必须大于 0")
    if args.profile_threads <= 0:
        raise SystemExit("profile-threads 必须大于 0")
    if args.profile_timeout <= 0:
        raise SystemExit("profile-timeout 必须大于 0")
    if args.face_threads <= 0:
        raise SystemExit("face-threads 必须大于 0")
    if args.face_timeout <= 0:
        raise SystemExit("face-timeout 必须大于 0")
    if args.live_interval <= 0:
        raise SystemExit("live-interval 必须大于 0")
    if not str(args.target_user_id).isdigit():
        raise SystemExit("target-user-id 必须是纯数字")

    headers = build_headers(args.referer_username)
    if args.x_ig_www_claim.strip():
        headers["x-ig-www-claim"] = args.x_ig_www_claim.strip()
    if args.x_web_session_id.strip():
        headers["x-web-session-id"] = args.x_web_session_id.strip()
    if args.cookie.strip():
        headers["cookie"] = args.cookie.strip()

    session = requests.Session()
    all_rows: List[Dict[str, Any]] = []
    seen_ids = set()
    reporter = LiveReporter(
        output_path=args.live_output,
        console_mode=args.live_console,
        snapshot_interval=args.live_interval,
    )

    max_id_cursor = args.start_max_id.strip() or str(args.count)
    req_count = resolve_request_count(max_id_cursor, args.count, args.cursor_count)
    page_progress = ProgressBar(args.pages, "Followers")

    print(
        f"开始抓取: target_user_id={args.target_user_id}, pages={args.pages}, "
        f"start_count={req_count}, start_max_id={max_id_cursor}, cursor_count={args.cursor_count}"
    )
    if reporter.enabled():
        print(f"实时列表输出: {args.live_output}")

    for page in range(1, args.pages + 1):
        payload = fetch_page(
            session=session,
            target_user_id=str(args.target_user_id),
            page=page,
            count=req_count,
            max_id=max_id_cursor,
            headers=headers,
        )

        users = payload.get("users", []) or []
        has_more = bool(payload.get("has_more", False))
        next_max_id = payload.get("next_max_id")
        page_new = 0
        for user in users:
            if not isinstance(user, dict):
                continue

            unique_id = user.get("id") or user.get("pk") or user.get("username")
            if unique_id in seen_ids:
                continue

            seen_ids.add(unique_id)
            row = dict(user)
            row["__page"] = page
            row["__request_count"] = req_count
            row["__request_max_id"] = max_id_cursor
            all_rows.append(row)
            if reporter:
                reporter.log("followers", row, f"page={page} count={req_count}")
            page_new += 1

        page_progress.update(
            page,
            (
                f"第{page:02d}页 返回 {len(users)} 新增 {page_new} 累计 {len(all_rows)} "
                f"count={req_count} max_id={str(max_id_cursor)[:32]}"
            ),
        )
        if reporter:
            reporter.snapshot(all_rows)

        if not has_more or not next_max_id:
            page_progress.finish("已无更多分页，提前结束")
            if reporter:
                reporter.snapshot(all_rows, force=True)
            break

        max_id_cursor = str(next_max_id)
        req_count = resolve_request_count(max_id_cursor, args.count, args.cursor_count)

        time.sleep(max(0.0, args.sleep))
    else:
        page_progress.finish("粉丝分页抓取完成")
        if reporter:
            reporter.snapshot(all_rows, force=True)

    enrich_rows_with_profiles(
        rows=all_rows,
        profile_api_url=args.profile_api_url,
        referer_username=args.referer_username,
        threads=args.profile_threads,
        timeout=args.profile_timeout,
        reporter=reporter,
    )
    enrich_rows_with_faces(
        rows=all_rows,
        face_api_url=args.face_api_url,
        threads=args.face_threads,
        timeout=args.face_timeout,
        reporter=reporter,
    )

    if reporter:
        reporter.snapshot(all_rows, force=True)
    output_path = write_excel(all_rows, args.output)
    print(f"完成，已写入: {output_path} (共 {len(all_rows)} 条)")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except requests.RequestException as exc:
        raise SystemExit(f"网络请求失败: {exc}") from exc
