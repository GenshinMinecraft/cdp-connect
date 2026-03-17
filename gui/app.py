#!/usr/bin/env python3
# -*- coding: utf-8 -*-

from __future__ import annotations

import csv
import os
import queue
import subprocess
import sys
import threading
import time
from pathlib import Path
from typing import Dict, List

import tkinter as tk
from tkinter import filedialog, messagebox, ttk


APP_DIR = Path(__file__).resolve().parent
PROJECT_ROOT = APP_DIR.parent
SCRIPT_PATH = PROJECT_ROOT / "ig_fans_list.py"
DEFAULT_OUTPUT = PROJECT_ROOT / "gui" / "output" / "ig_fans_list.xlsx"
DEFAULT_LIVE_OUTPUT = PROJECT_ROOT / "gui" / "output" / "ig_fans_live.csv"

DISPLAY_COLUMNS = [
    "用户ID",
    "用户名",
    "全名",
    "是否私密账号",
    "资料_是否私密账号",
    "是否匿名头像",
    "强ID",
    "资料_pic_url",
    "资料_follower_count",
    "资料_following_count",
    "资料_media_count",
    "资料_biography",
    "人脸_found",
    "人脸_男女",
    "人脸_年龄",
    "来源页码",
    "请求count",
    "请求max_id",
    "资料状态",
    "人脸状态",
]

WIDE_COLUMNS = {"资料_pic_url", "资料_biography", "请求max_id", "资料状态", "人脸状态"}


class IGFansGuiApp:
    def __init__(self, root: tk.Tk) -> None:
        self.root = root
        self.root.title("Instagram 粉丝抓取 GUI")
        self.root.geometry("1650x980")
        self.root.minsize(1320, 820)

        self.process: subprocess.Popen[str] | None = None
        self.process_thread: threading.Thread | None = None
        self.log_queue: queue.Queue[str] = queue.Queue()
        self.current_rows: List[Dict[str, str]] = []
        self.last_live_mtime = 0.0
        self.last_live_path = ""
        self.last_output_path = ""

        self._build_variables()
        self._build_layout()
        self._set_idle_state()

        self.root.after(200, self._poll_log_queue)
        self.root.after(800, self._poll_live_csv)
        self.root.protocol("WM_DELETE_WINDOW", self._on_close)

    def _build_variables(self) -> None:
        self.target_user_id_var = tk.StringVar(value="1156409790")
        self.referer_username_var = tk.StringVar(value="ikai1013")
        self.pages_var = tk.StringVar(value="20")
        self.count_var = tk.StringVar(value="25")
        self.cursor_count_var = tk.StringVar(value="12")
        self.start_max_id_var = tk.StringVar(value="")
        self.profile_api_url_var = tk.StringVar(value="http://127.0.0.1:7080/ig/profile")
        self.profile_threads_var = tk.StringVar(value="12")
        self.profile_timeout_var = tk.StringVar(value="20")
        self.face_api_url_var = tk.StringVar(value="http://127.0.0.1:7080/facepp/detect")
        self.face_threads_var = tk.StringVar(value="8")
        self.face_timeout_var = tk.StringVar(value="25")
        self.live_console_var = tk.StringVar(value="off")
        self.live_interval_var = tk.StringVar(value="1.0")
        self.sleep_var = tk.StringVar(value="0.2")
        self.output_var = tk.StringVar(value=str(DEFAULT_OUTPUT))
        self.live_output_var = tk.StringVar(value=str(DEFAULT_LIVE_OUTPUT))
        self.x_ig_www_claim_var = tk.StringVar(value="")
        self.x_web_session_id_var = tk.StringVar(value="")
        self.status_var = tk.StringVar(value="空闲")
        self.summary_var = tk.StringVar(value="等待任务")
        self.live_info_var = tk.StringVar(value="实时列表尚未生成")
        self.filter_var = tk.StringVar(value="")
        self.max_preview_var = tk.StringVar(value="300")
        self.profile_progress_var = tk.StringVar(value="0/0")
        self.face_progress_var = tk.StringVar(value="0/0")
        self.page_progress_var = tk.StringVar(value="0/0")
        self.last_update_var = tk.StringVar(value="-")
        self.cookie_text_widget: tk.Text | None = None

    def _build_layout(self) -> None:
        self.root.columnconfigure(0, weight=1)
        self.root.rowconfigure(3, weight=1)

        toolbar = ttk.Frame(self.root, padding=(12, 10))
        toolbar.grid(row=0, column=0, sticky="ew")
        toolbar.columnconfigure(8, weight=1)

        ttk.Button(toolbar, text="开始抓取", command=self.start_run).grid(row=0, column=0, padx=(0, 8))
        ttk.Button(toolbar, text="停止任务", command=self.stop_run).grid(row=0, column=1, padx=(0, 8))
        ttk.Button(toolbar, text="打开实时列表", command=self.open_live_output).grid(row=0, column=2, padx=(0, 8))
        ttk.Button(toolbar, text="打开导出目录", command=self.open_output_dir).grid(row=0, column=3, padx=(0, 8))

        ttk.Label(toolbar, text="过滤用户名/ID").grid(row=0, column=4, padx=(18, 6))
        filter_entry = ttk.Entry(toolbar, textvariable=self.filter_var, width=22)
        filter_entry.grid(row=0, column=5, padx=(0, 8))
        filter_entry.bind("<KeyRelease>", lambda _event: self._refresh_treeview())

        ttk.Label(toolbar, text="预览条数").grid(row=0, column=6, padx=(12, 6))
        preview_spin = ttk.Spinbox(toolbar, from_=50, to=5000, increment=50, textvariable=self.max_preview_var, width=8)
        preview_spin.grid(row=0, column=7, padx=(0, 8))
        preview_spin.bind("<<Increment>>", lambda _event: self._refresh_treeview())
        preview_spin.bind("<<Decrement>>", lambda _event: self._refresh_treeview())
        preview_spin.bind("<KeyRelease>", lambda _event: self._refresh_treeview())

        ttk.Label(toolbar, textvariable=self.status_var, anchor="e").grid(row=0, column=8, sticky="e")

        summary = ttk.LabelFrame(self.root, text="任务概览", padding=(12, 10))
        summary.grid(row=1, column=0, sticky="ew", padx=12)
        summary.columnconfigure(1, weight=1)
        summary.columnconfigure(3, weight=1)

        ttk.Label(summary, text="总览").grid(row=0, column=0, sticky="w")
        ttk.Label(summary, textvariable=self.summary_var).grid(row=0, column=1, sticky="w", padx=(6, 18))
        ttk.Label(summary, text="实时列表").grid(row=0, column=2, sticky="w")
        ttk.Label(summary, textvariable=self.live_info_var).grid(row=0, column=3, sticky="w", padx=(6, 0))

        ttk.Label(summary, text="分页进度").grid(row=1, column=0, sticky="w", pady=(10, 0))
        self.page_bar = ttk.Progressbar(summary, mode="determinate", maximum=1)
        self.page_bar.grid(row=1, column=1, sticky="ew", pady=(10, 0))
        ttk.Label(summary, textvariable=self.page_progress_var).grid(row=1, column=2, sticky="w", padx=(12, 0), pady=(10, 0))

        ttk.Label(summary, text="资料进度").grid(row=2, column=0, sticky="w", pady=(10, 0))
        self.profile_bar = ttk.Progressbar(summary, mode="determinate", maximum=1)
        self.profile_bar.grid(row=2, column=1, sticky="ew", pady=(10, 0))
        ttk.Label(summary, textvariable=self.profile_progress_var).grid(row=2, column=2, sticky="w", padx=(12, 0), pady=(10, 0))

        ttk.Label(summary, text="人脸进度").grid(row=3, column=0, sticky="w", pady=(10, 0))
        self.face_bar = ttk.Progressbar(summary, mode="determinate", maximum=1)
        self.face_bar.grid(row=3, column=1, sticky="ew", pady=(10, 0))
        ttk.Label(summary, textvariable=self.face_progress_var).grid(row=3, column=2, sticky="w", padx=(12, 0), pady=(10, 0))

        ttk.Label(summary, text="最后刷新").grid(row=3, column=3, sticky="e", pady=(10, 0))
        ttk.Label(summary, textvariable=self.last_update_var).grid(row=3, column=4, sticky="w", padx=(6, 0), pady=(10, 0))

        notebook = ttk.Notebook(self.root)
        notebook.grid(row=2, column=0, sticky="nsew", padx=12, pady=(10, 0))
        self.root.rowconfigure(2, weight=0)
        self.root.rowconfigure(3, weight=1)

        config_tab = ttk.Frame(notebook, padding=(12, 12))
        advanced_tab = ttk.Frame(notebook, padding=(12, 12))
        notebook.add(config_tab, text="任务参数")
        notebook.add(advanced_tab, text="高级请求头")

        self._build_config_tab(config_tab)
        self._build_advanced_tab(advanced_tab)

        table_frame = ttk.LabelFrame(self.root, text="实时列表", padding=(8, 8))
        table_frame.grid(row=3, column=0, sticky="nsew", padx=12, pady=(10, 0))
        table_frame.rowconfigure(0, weight=1)
        table_frame.columnconfigure(0, weight=1)

        self.tree = ttk.Treeview(table_frame, columns=DISPLAY_COLUMNS, show="headings", height=20)
        for column in DISPLAY_COLUMNS:
            width = 140
            if column in WIDE_COLUMNS:
                width = 280
            if column in {"用户ID", "用户名", "全名", "强ID"}:
                width = 160
            self.tree.heading(column, text=column)
            self.tree.column(column, width=width, minwidth=80, stretch=True, anchor="w")

        y_scroll = ttk.Scrollbar(table_frame, orient="vertical", command=self.tree.yview)
        x_scroll = ttk.Scrollbar(table_frame, orient="horizontal", command=self.tree.xview)
        self.tree.configure(yscrollcommand=y_scroll.set, xscrollcommand=x_scroll.set)

        self.tree.grid(row=0, column=0, sticky="nsew")
        y_scroll.grid(row=0, column=1, sticky="ns")
        x_scroll.grid(row=1, column=0, sticky="ew")

        log_frame = ttk.LabelFrame(self.root, text="日志", padding=(8, 8))
        log_frame.grid(row=4, column=0, sticky="ew", padx=12, pady=(10, 12))
        log_frame.columnconfigure(0, weight=1)
        log_frame.rowconfigure(0, weight=1)
        self.log_text = tk.Text(log_frame, height=12, wrap="word")
        self.log_text.grid(row=0, column=0, sticky="ew")
        self.log_text.configure(font=("Segoe UI", 10))
        log_scroll = ttk.Scrollbar(log_frame, orient="vertical", command=self.log_text.yview)
        log_scroll.grid(row=0, column=1, sticky="ns")
        self.log_text.configure(yscrollcommand=log_scroll.set)
        self.log_text.configure(state="disabled")

    def _build_config_tab(self, parent: ttk.Frame) -> None:
        for column in range(4):
            parent.columnconfigure(column, weight=1 if column % 2 else 0)

        fields = [
            ("目标用户ID", self.target_user_id_var),
            ("Referer 用户名", self.referer_username_var),
            ("抓取页数", self.pages_var),
            ("第一页 count", self.count_var),
            ("游标 count", self.cursor_count_var),
            ("起始 max_id", self.start_max_id_var),
            ("Profile API", self.profile_api_url_var),
            ("Profile 线程数", self.profile_threads_var),
            ("Profile 超时", self.profile_timeout_var),
            ("Face API", self.face_api_url_var),
            ("Face 线程数", self.face_threads_var),
            ("Face 超时", self.face_timeout_var),
            ("实时输出 CSV", self.live_output_var),
            ("最终 Excel", self.output_var),
            ("实时刷新秒数", self.live_interval_var),
            ("分页间隔秒数", self.sleep_var),
        ]

        for index, (label, variable) in enumerate(fields):
            row = index // 2
            col = (index % 2) * 2
            ttk.Label(parent, text=label).grid(row=row, column=col, sticky="w", padx=(0, 8), pady=6)
            entry = ttk.Entry(parent, textvariable=variable)
            entry.grid(row=row, column=col + 1, sticky="ew", padx=(0, 18), pady=6)

        browse_row = (len(fields) + 1) // 2 + 1
        ttk.Button(parent, text="选择实时列表路径", command=self.choose_live_output).grid(
            row=browse_row,
            column=1,
            sticky="w",
            pady=(16, 0),
        )
        ttk.Button(parent, text="选择 Excel 路径", command=self.choose_output).grid(
            row=browse_row,
            column=3,
            sticky="w",
            pady=(16, 0),
        )

    def _build_advanced_tab(self, parent: ttk.Frame) -> None:
        for column in range(2):
            parent.columnconfigure(column, weight=1)

        ttk.Label(parent, text="x-ig-www-claim").grid(row=0, column=0, sticky="w")
        ttk.Entry(parent, textvariable=self.x_ig_www_claim_var).grid(row=1, column=0, sticky="ew", padx=(0, 18), pady=(4, 12))

        ttk.Label(parent, text="x-web-session-id").grid(row=0, column=1, sticky="w")
        ttk.Entry(parent, textvariable=self.x_web_session_id_var).grid(row=1, column=1, sticky="ew", pady=(4, 12))

        ttk.Label(parent, text="终端日志级别").grid(row=2, column=0, sticky="w")
        live_console_box = ttk.Combobox(
            parent,
            textvariable=self.live_console_var,
            values=["off", "followers", "all"],
            state="readonly",
        )
        live_console_box.grid(row=3, column=0, sticky="w", pady=(4, 12))

        ttk.Label(parent, text="Cookie").grid(row=4, column=0, sticky="w")
        self.cookie_text_widget = tk.Text(parent, height=9, wrap="word")
        self.cookie_text_widget.grid(row=5, column=0, columnspan=2, sticky="nsew", pady=(4, 0))
        parent.rowconfigure(5, weight=1)

    def _append_log(self, message: str) -> None:
        self.log_text.configure(state="normal")
        self.log_text.insert("end", message)
        self.log_text.see("end")
        self.log_text.configure(state="disabled")

    def _set_idle_state(self) -> None:
        if self.process is None:
            self.status_var.set("空闲")

    def _set_running_state(self) -> None:
        self.status_var.set("运行中")

    def _collect_command(self) -> List[str]:
        command = [
            sys.executable,
            "-X",
            "utf8",
            str(SCRIPT_PATH),
            "--target-user-id",
            self.target_user_id_var.get().strip(),
            "--referer-username",
            self.referer_username_var.get().strip(),
            "--pages",
            self.pages_var.get().strip(),
            "--count",
            self.count_var.get().strip(),
            "--cursor-count",
            self.cursor_count_var.get().strip(),
            "--profile-api-url",
            self.profile_api_url_var.get().strip(),
            "--profile-threads",
            self.profile_threads_var.get().strip(),
            "--profile-timeout",
            self.profile_timeout_var.get().strip(),
            "--face-api-url",
            self.face_api_url_var.get().strip(),
            "--face-threads",
            self.face_threads_var.get().strip(),
            "--face-timeout",
            self.face_timeout_var.get().strip(),
            "--live-output",
            self.live_output_var.get().strip(),
            "--live-console",
            self.live_console_var.get().strip(),
            "--live-interval",
            self.live_interval_var.get().strip(),
            "--sleep",
            self.sleep_var.get().strip(),
            "--output",
            self.output_var.get().strip(),
        ]

        optional_pairs = [
            ("--start-max-id", self.start_max_id_var.get().strip()),
            ("--x-ig-www-claim", self.x_ig_www_claim_var.get().strip()),
            ("--x-web-session-id", self.x_web_session_id_var.get().strip()),
        ]
        for flag, value in optional_pairs:
            if value:
                command.extend([flag, value])

        cookie_value = ""
        if self.cookie_text_widget is not None:
            cookie_value = self.cookie_text_widget.get("1.0", "end").strip()
        if cookie_value:
            command.extend(["--cookie", cookie_value])

        return command

    def _validate(self) -> bool:
        if not SCRIPT_PATH.exists():
            messagebox.showerror("缺少脚本", f"未找到抓取脚本: {SCRIPT_PATH}")
            return False

        required_numeric = {
            "目标用户ID": self.target_user_id_var.get().strip(),
            "抓取页数": self.pages_var.get().strip(),
            "第一页 count": self.count_var.get().strip(),
            "游标 count": self.cursor_count_var.get().strip(),
            "Profile 线程数": self.profile_threads_var.get().strip(),
            "Face 线程数": self.face_threads_var.get().strip(),
        }
        for label, value in required_numeric.items():
            if not value.isdigit():
                messagebox.showerror("参数错误", f"{label} 必须是正整数")
                return False

        float_fields = {
            "Profile 超时": self.profile_timeout_var.get().strip(),
            "Face 超时": self.face_timeout_var.get().strip(),
            "实时刷新秒数": self.live_interval_var.get().strip(),
            "分页间隔秒数": self.sleep_var.get().strip(),
        }
        for label, value in float_fields.items():
            try:
                if float(value) <= 0 and label != "分页间隔秒数":
                    raise ValueError
                if label == "分页间隔秒数" and float(value) < 0:
                    raise ValueError
            except ValueError:
                messagebox.showerror("参数错误", f"{label} 必须是合法数字")
                return False

        if not self.output_var.get().strip():
            messagebox.showerror("参数错误", "最终 Excel 路径不能为空")
            return False
        if not self.live_output_var.get().strip():
            messagebox.showerror("参数错误", "实时输出 CSV 路径不能为空")
            return False

        return True

    def _clear_run_state(self) -> None:
        self.current_rows = []
        self.last_live_mtime = 0.0
        self.last_output_path = self.output_var.get().strip()
        self.last_live_path = self.live_output_var.get().strip()
        self.summary_var.set("等待任务")
        self.live_info_var.set("实时列表尚未生成")
        self.page_progress_var.set("0/0")
        self.profile_progress_var.set("0/0")
        self.face_progress_var.set("0/0")
        self.last_update_var.set("-")
        self.page_bar.configure(maximum=1, value=0)
        self.profile_bar.configure(maximum=1, value=0)
        self.face_bar.configure(maximum=1, value=0)
        self._refresh_treeview()

        live_path = self.last_live_path
        if live_path:
            try:
                Path(live_path).unlink(missing_ok=True)
            except OSError:
                pass

    def start_run(self) -> None:
        if self.process is not None:
            messagebox.showwarning("任务运行中", "请先停止当前任务")
            return
        if not self._validate():
            return

        command = self._collect_command()
        self._clear_run_state()
        self.log_text.configure(state="normal")
        self.log_text.delete("1.0", "end")
        self.log_text.configure(state="disabled")
        self._append_log(f"$ {' '.join(command)}\n")

        try:
            env = os.environ.copy()
            env["PYTHONUTF8"] = "1"
            env["PYTHONIOENCODING"] = "utf-8"
            self.process = subprocess.Popen(
                command,
                cwd=str(PROJECT_ROOT),
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
                bufsize=1,
                env=env,
            )
        except OSError as exc:
            self.process = None
            messagebox.showerror("启动失败", str(exc))
            return

        self._set_running_state()
        self.process_thread = threading.Thread(target=self._read_process_output, daemon=True)
        self.process_thread.start()

    def stop_run(self) -> None:
        if self.process is None:
            return

        self._append_log("请求停止任务...\n")
        try:
            self.process.terminate()
        except OSError:
            pass

    def _read_process_output(self) -> None:
        assert self.process is not None
        process = self.process
        if process.stdout is not None:
            for line in process.stdout:
                normalized = line.replace("\r", "\n")
                self.log_queue.put(normalized)
        return_code = process.wait()
        self.log_queue.put(f"\n[进程结束] returncode={return_code}\n")
        self.log_queue.put("__PROCESS_EXIT__")

    def _poll_log_queue(self) -> None:
        while True:
            try:
                message = self.log_queue.get_nowait()
            except queue.Empty:
                break

            if message == "__PROCESS_EXIT__":
                return_code = self.process.returncode if self.process is not None else None
                self.process = None
                self.process_thread = None
                self.status_var.set("已完成" if return_code == 0 else f"失败/停止 ({return_code})")
                self._poll_live_csv(force=True)
                continue

            self._append_log(message)

        self.root.after(200, self._poll_log_queue)

    def _poll_live_csv(self, force: bool = False) -> None:
        self._update_live_csv(force=force)
        if not force:
            self.root.after(800, self._poll_live_csv)

    def _update_live_csv(self, force: bool = False) -> None:
        live_path = self.live_output_var.get().strip()
        if live_path:
            csv_path = Path(live_path)
            if not csv_path.suffix:
                csv_path = csv_path.with_suffix(".csv")
            if csv_path.exists():
                try:
                    mtime = csv_path.stat().st_mtime
                    if force or mtime != self.last_live_mtime:
                        self.last_live_mtime = mtime
                        self._load_live_csv(csv_path)
                except OSError as exc:
                    self.live_info_var.set(f"读取实时列表失败: {exc}")

    def _load_live_csv(self, csv_path: Path) -> None:
        rows: List[Dict[str, str]] = []
        with csv_path.open("r", encoding="utf-8-sig", newline="") as fh:
            reader = csv.DictReader(fh)
            for row in reader:
                rows.append({key: (value or "") for key, value in row.items()})

        self.current_rows = rows
        self.live_info_var.set(f"{csv_path} | 共 {len(rows)} 条")
        self.last_update_var.set(time.strftime("%H:%M:%S"))
        self._update_summary(rows)
        self._refresh_treeview()

    def _update_summary(self, rows: List[Dict[str, str]]) -> None:
        total_rows = len(rows)
        target_pages = self._safe_int(self.pages_var.get().strip(), default=0)
        current_page = 0
        for row in rows:
            current_page = max(current_page, self._safe_int(row.get("来源页码", ""), default=0))

        profile_done = sum(1 for row in rows if row.get("资料状态") == "完成")
        profile_failed = sum(1 for row in rows if row.get("资料状态", "").startswith("失败"))
        profile_skipped = sum(1 for row in rows if row.get("资料状态", "").startswith("跳过"))
        profile_processed = profile_done + profile_failed + profile_skipped

        face_done = sum(1 for row in rows if row.get("人脸状态") == "完成")
        face_failed = sum(1 for row in rows if row.get("人脸状态", "").startswith("失败"))
        face_skipped = sum(1 for row in rows if row.get("人脸状态", "").startswith("跳过"))
        face_processed = face_done + face_failed + face_skipped

        self.summary_var.set(
            f"粉丝 {total_rows} 条 | Profile 完成 {profile_done} 失败 {profile_failed} | "
            f"Face 完成 {face_done} 失败 {face_failed}"
        )

        self.page_bar.configure(maximum=max(1, target_pages), value=min(current_page, max(1, target_pages)))
        self.profile_bar.configure(maximum=max(1, total_rows), value=min(profile_processed, max(1, total_rows)))
        self.face_bar.configure(maximum=max(1, total_rows), value=min(face_processed, max(1, total_rows)))

        self.page_progress_var.set(f"{current_page}/{target_pages or 0}")
        self.profile_progress_var.set(f"{profile_processed}/{total_rows}")
        self.face_progress_var.set(f"{face_processed}/{total_rows}")

    def _refresh_treeview(self) -> None:
        for item in self.tree.get_children():
            self.tree.delete(item)

        rows = list(self.current_rows)
        keyword = self.filter_var.get().strip().lower()
        if keyword:
            rows = [
                row
                for row in rows
                if keyword in row.get("用户ID", "").lower()
                or keyword in row.get("用户名", "").lower()
                or keyword in row.get("全名", "").lower()
            ]

        limit = self._safe_int(self.max_preview_var.get().strip(), default=300)
        if limit > 0:
            rows = rows[:limit]

        for row in rows:
            values = [self._shrink_text(row.get(column, "")) for column in DISPLAY_COLUMNS]
            self.tree.insert("", "end", values=values)

    def _shrink_text(self, value: str) -> str:
        if value is None:
            return ""
        text = str(value)
        if len(text) <= 140:
            return text
        return text[:137] + "..."

    def _safe_int(self, value: str, default: int) -> int:
        try:
            return int(value)
        except (TypeError, ValueError):
            return default

    def choose_output(self) -> None:
        path = filedialog.asksaveasfilename(
            title="选择 Excel 输出路径",
            defaultextension=".xlsx",
            filetypes=[("Excel", "*.xlsx"), ("All Files", "*.*")],
            initialdir=str(DEFAULT_OUTPUT.parent),
            initialfile=Path(self.output_var.get().strip() or DEFAULT_OUTPUT.name).name,
        )
        if path:
            self.output_var.set(path)

    def choose_live_output(self) -> None:
        path = filedialog.asksaveasfilename(
            title="选择实时 CSV 路径",
            defaultextension=".csv",
            filetypes=[("CSV", "*.csv"), ("All Files", "*.*")],
            initialdir=str(DEFAULT_LIVE_OUTPUT.parent),
            initialfile=Path(self.live_output_var.get().strip() or DEFAULT_LIVE_OUTPUT.name).name,
        )
        if path:
            self.live_output_var.set(path)

    def open_live_output(self) -> None:
        path = Path(self.live_output_var.get().strip())
        if not path.suffix:
            path = path.with_suffix(".csv")
        if not path.exists():
            messagebox.showwarning("文件不存在", f"未找到实时列表文件: {path}")
            return
        os.startfile(str(path))

    def open_output_dir(self) -> None:
        output_path = Path(self.output_var.get().strip())
        if not output_path.parent.exists():
            output_path.parent.mkdir(parents=True, exist_ok=True)
        os.startfile(str(output_path.parent))

    def _on_close(self) -> None:
        if self.process is not None:
            should_close = messagebox.askyesno("退出确认", "任务仍在运行，是否停止并退出？")
            if not should_close:
                return
            self.stop_run()
            self.root.after(400, self.root.destroy)
            return
        self.root.destroy()


def main() -> int:
    root = tk.Tk()
    style = ttk.Style()
    if "vista" in style.theme_names():
        style.theme_use("vista")
    elif "clam" in style.theme_names():
        style.theme_use("clam")

    root.option_add("*Font", ("Segoe UI", 10))
    style.configure("Treeview", font=("Segoe UI", 9), rowheight=24)
    style.configure("Treeview.Heading", font=("Segoe UI Semibold", 9))

    app = IGFansGuiApp(root)
    root.mainloop()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
