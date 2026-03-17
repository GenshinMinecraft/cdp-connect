# GUI

本地桌面版 Instagram 粉丝抓取界面。

## 启动

在项目根目录执行：

```bash
python gui/app.py
```

或在 Windows 下直接双击：

```text
gui/run_gui.bat
```

## 依赖

GUI 本身使用 `tkinter`，不需要额外 GUI 依赖。

抓取逻辑依赖：

```bash
pip install requests openpyxl
```

## 功能

- 图形化填写抓取参数
- 启动/停止任务
- 读取 `ig_fans_list.py` 生成的实时 CSV
- 实时显示表格、分页进度、profile 进度、人脸进度
- 查看运行日志
- 打开实时 CSV 和导出目录
