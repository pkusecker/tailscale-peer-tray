# Tailscale 托盘状态（TailscalePeerTray）

在 Windows 任务栏通知区域实时显示 Tailscale 当前连接是 **P2P 直连** 还是 **中转（DERP / 对等中继）**，并在菜单里列出每台在线设备的具体路径。

> 当前版本为 **Rust 重写版**：使用纯 Win32 API + GDI+ 原生实现，不依赖 .NET、WebView 或任何第三方运行时 DLL（仅依赖 Windows 系统 DLL），单文件 `dist\TailscalePeerTray.exe` 约 560 KB。

![图标状态预览](docs/icon-preview.png)

![菜单预览（合成数据）](docs/menu-preview.png)

> 菜单图使用 `tests/fixtures/mixed.json` 的合成数据，由 Rust 版程序的 `--dump-menu` 离屏渲染得到；真实菜单会根据本机 Tailscale 状态实时生成。

## 图标说明

| 图标 | 状态 | 含义 |
| --- | --- | --- |
| 绿色 `P` | Direct | 在线设备全部为直连（P2P） |
| 橙色 `R` | Relay | 在线设备全部为中转（DERP 或对等中继） |
| 左绿 `P` + 右橙 `R` | Mixed | 同时存在直连和中转；图标为分色 |
| 蓝色 `TS` | NoOnlinePeers | Tailscale 已连接，但没有在线对端设备 |
| 蓝色 `…` | Pending | 有在线对端，但尚未建立数据会话（无流量/握手） |
| 灰色 `–` | Inactive | Tailscale 未运行 / 已断开 / 需要登录（`BackendState != Running`） |
| 红色 `!` | Error | 找不到 `tailscale.exe`、命令超时或状态无法解析 |

## 功能

- **每 2 秒自动刷新**（可用 `--interval` 调整，范围 500–60000 毫秒），只调用只读命令 `tailscale status --json`，不联网、不修改 Tailscale 设置。
- **悬浮提示**：鼠标停在托盘图标上即可看到汇总与在线设备路径（严格控制在 Windows 63 个 UTF-16 字符限制内）。
- **左键/右键菜单**（Windows 11 原生圆角菜单，含 ComCtl32 v6 清单）：
  - 顶部汇总：在线数、直连数、中转数、待连接数，以及本机名称与 IP。
  - 在线设备列表：DERP 中转（橙点）→ 对等中继（橙点）→ 直连（绿点）→ 等待连接（蓝点）排序；每项显示 `设备名  ·  直连 (P2P)` / `中转 (DERP hkg)` / `中转 (对等中继 100.64.0.9)` 等。
  - 悬停设备项显示多行提示（IP、系统、路径/区域/端点、收发流量）；**点击设备项复制其 Tailscale IP**。
  - `离线设备 (N)` 子菜单：显示离线设备与最后在线时间，同样可点击复制 IP。
  - `立即刷新`、`复制本机 IP`、`打开 Tailscale 管理台`、`开机自动启动`、`连接变化通知`、`退出`。
- **状态变化气泡通知**（可在菜单关闭）：
  - 直连 → 中转：警告“连接变为中转”。
  - 中转 → 直连：提示“连接变为直连”。
  - 待连接 → 直连/中转、DERP 区域/对等中继地址变化也会提示。
  - 程序启动、Tailscale 重启、读取失败或电脑休眠超过阈值后会重置基线，不会误报。
- **开机自启开关**：菜单勾选后写入当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\TailscalePeerTray`，指向当前 exe 的完整路径。默认不开启；移动 exe 后请重新勾选。
- **单实例运行**：使用 `Local\TailscalePeerTray.SingleInstance` 互斥锁，重复启动只提示并退出。仅使用当前用户权限（`asInvoker`），无需管理员。

## 直连 / 中转的判定规则

1. `Online == false` → **离线**（即使 JSON 里存在 `Relay` 也不计为中转）。
2. `CurAddr` 非空 → **直连（P2P）**。
3. `PeerRelay` 非空 → **对等中继**。
4. `Relay` 非空，且 `Active == true` 或已产生流量（`TxBytes/RxBytes != 0`）或已有 WireGuard 握手（`LastHandshake` 晚于公元 1 年）→ **DERP 中转**。
5. 设备在线，但不满足以上任何条件 → **等待连接**（`Pending`）。

## 命令行选项

| 选项 | 说明 |
| --- | --- |
| `--interval <毫秒>` | 状态刷新间隔，默认 `2000`，自动夹取在 500–60000 |
| `--tailscale <路径>` | 指定 `tailscale.exe`；默认依次查找 `TAILSCALE_EXE` 环境变量、`%ProgramFiles%\Tailscale`、`%ProgramFiles(x86)%\Tailscale`、`%LOCALAPPDATA%\Tailscale`、`PATH` |
| `--status-file <JSON>` | 不调用 CLI，读取指定状态文件（预览/测试用；此模式隐藏开机自启项、不占用单实例锁） |
| `--dump-menu <PNG>` | 读取一次状态后把菜单离屏渲染为 PNG 并退出（可独立使用或配合 `--status-file`） |
| `--help` / `-h` / `/?` | 弹出帮助说明对话框 |

## 构建与测试

### 依赖环境

- Windows 10/11 x64。
- Rust stable **GNU 工具链**：`x86_64-pc-windows-gnu`（本项目使用 `rust-lld` 直接链接，见 `.cargo/config.toml`，无需 Visual Studio / MSVC）。
- MinGW-w64 binutils（需要在 `PATH` 中可找到 `dlltool.exe` 和 `windres.exe`；标准 MSYS2 UCRT64 / MinGW-w64 安装均已包含）。

依赖仅 `serde_json`、`chrono`、`windows-sys`（`raw-dylib` 直接链接系统 DLL，配合本地 `build.rs` 调用 `windres` 嵌入图标和 manifest）。

### 一键脚本

```bat
build.cmd
```

- 编译 `target\release\TailscalePeerTray.exe` 并复制到 `dist\TailscalePeerTray.exe`。

```bat
test.cmd
```

- 执行 `cargo test --all-targets`，运行 `tests/status_tests.rs`（完整移植原 C# 版的 114 项断言，覆盖直连、DERP、对等中继、混合、无在线设备、仅离线、Pending、Stopped/NeedsLogin、非法 JSON、63 字符提示上限、状态变化检测、字节格式化等）以及测试夹具 `tests/fixtures/*.json`。

如需手动运行 Cargo 命令，请先把 MinGW-w64 `bin` 目录加入当前会话 `PATH`。

### 生成预览图

```bat
cargo run --release --example render_icons -- docs/icon-preview.png
dist\TailscalePeerTray.exe --status-file tests\fixtures\mixed.json --dump-menu docs\menu-preview.png
```

## 项目结构

```
Cargo.toml / Cargo.lock   Rust 依赖与 release 优化配置
build.rs                  调用 windres 编译并链接 app.ico 与 app.manifest 资源
.cargo/config.toml        windows-gnu 使用 rust-lld 链接器
src/
  main.rs                 命令行解析、DPI、单实例互斥锁、GDI+ 初始化入口
  lib.rs                  库模块导出（供托盘二进制与集成测试共用）
  model.rs                状态模型、JSON 解析、分类汇总、提示文本、变化检测
  tailscale.rs            查找并调用 tailscale.exe（带超时），或读取状态文件
  icon.rs                 GDI+ 托盘图标、菜单圆点、菜单 PNG 离屏渲染
  menu.rs                 菜单规格与动作模型（真实菜单与预览共用）
  tray.rs                 Win32 消息循环、托盘图标、原生菜单、多行提示、剪贴板、气泡通知
  registry.rs             HKCU 开机自启与通知开关读写
  app.manifest            asInvoker + DPI 感知 + ComCtl32 v6 清单
examples/
  render_icons.rs         生成暗色/亮色背景图标预览图
tests/
  status_tests.rs         集成单元测试
  fixtures/*.json         合成状态数据与坏数据
docs/                     图标与菜单预览图
dist/TailscalePeerTray.exe 可直接运行的编译产物
```

## 已知限制

- 仅支持 Windows 10/11 x64。
- 托盘图标状态是聚合结果：只要存在任意一台中转设备，图标就带橙色；具体哪台看菜单（中转排在最前）。
- 悬浮提示固定上限 63 字符；设备较多时只显示部分设备并带 `, +N`，完整列表在菜单中。
- 读取依赖 `tailscale status --json` 的字段（`Online / Active / CurAddr / Relay / PeerRelay / TxBytes / RxBytes / LastHandshake`）；若字段缺失，最坏情况降级为“等待连接”，不会误报为直连或中转。
- exe 未做代码签名，首次运行可能触发 SmartScreen 提示；可自行从源码构建。
- 本项目为非官方工具，与 Tailscale Inc. 无关。
