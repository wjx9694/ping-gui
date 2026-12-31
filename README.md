# ping-gui

Windows 桌面 Ping 图形工具，使用 Rust 纯 Win32 API 编写，**零第三方依赖**，编译后只有一个约 700 KB 的绿色 exe。

## 界面预览

![ping-gui 主界面](screenshot.png)

## 功能

- **开始 / 持续**：输入 IP 或域名及 ping 参数（默认 `-n 4`）执行 ping；「持续」自动转换为 `ping -t` 持续测试，自动去掉参数中的 `-n <次数>` 以免冲突。
- **停止**：运行中随时中断并输出 `[已停止]`。
- **一键网络自检**：按自定义的三步目标依次 ping（默认：自动网关 → `223.5.5.5` → `baidu.com`），每一步给出通/不通结论，末尾输出总览；三步目标可在「设置」里修改，第 1 项留空或填「自动网关」时自动读取本机默认网关。
- **历史记录**：自动记忆最近 20 条目标，去重置顶，下拉框可直接选择；启动默认填入历史首条，历史为空时默认 `223.5.5.5`。
- **结果管理**：最新一次结果始终显示在最上部；不自动清屏，仅在点「清屏」、点「清空」或累计超过 5 次 ping 后清理旧内容。
- **清空**：一键清空目标输入框与历史记录。
- **界面**：圆角扁平自绘按钮，带悬停/按下反馈；浅灰窗口配白色输入框与结果区。

## 直接使用

从 [Releases 下载 ping-gui.exe](https://github.com/wjx9694/ping-gui/releases/download/v1.0.0/ping-gui.exe)，双击运行即可，无需安装 Rust 或任何运行库（仅依赖 Windows 系统自带的 user32 / gdi32 / kernel32 和 `ping.exe`）。

- 适用：Windows 10 / 11（64 位）；Windows 7 可能缺少系统同步 API 而无法启动。
- 未做代码签名，首次运行可能出现 SmartScreen 提示，选择「更多信息 → 仍要运行」。
- 配置文件 `ping-gui.ini` 与 exe 同目录；若放在无写权限的目录（如 `C:\Program Files`），程序仍可正常运行，只是不保存配置。

## 配置文件

与 exe 同目录的 `ping-gui.ini`：

```ini
[check]
1=192.168.1.1
2=223.5.5.5
3=baidu.com

[history]
1=baidu.com
2=8.8.8.8
```

- `[check]`：自检三步目标，`1=` 留空表示自动获取默认网关。
- `[history]`：ping 历史，`1=` 为最近使用。
- 首次启动若不存在 ini，会自动迁移旧版 `check.txt` / `history.txt` 并删除它们。

## 从源码编译

需要 Rust 工具链（推荐 `stable-x86_64-pc-windows-gnu`）：

```bash
cargo build --release
```

产物在 `target/release/ping-gui.exe`。

项目结构：

| 文件 | 说明 |
|---|---|
| `src/main.rs` | 全部 Rust 源码 |
| `Cargo.toml` / `Cargo.lock` | 项目配置，无第三方依赖 |
| `build.rs` | 链接 `icon_res.o`，把图标嵌入 exe |
| `icon.ico` | 图标源文件 |
| `icon_res.o` | 含 `RT_ICON` / `RT_GROUP_ICON` 的 Windows `.rsrc` 资源对象 |

`target/` 下全是 Cargo 编译缓存，可随时删除重建。
