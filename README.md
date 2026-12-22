# Tailscale 托盘状态（TailscalePeerTray）

在 Windows 任务栏通知区域实时显示 Tailscale 当前连接是 **P2P 直连** 还是 **中转（DERP / 对等中继）**，并在菜单里列出每台在线设备的具体路径。

![图标状态预览](docs/icon-preview-dark.png)

![菜单预览（合成数据）](docs/menu-preview.png)

> 上面的菜单图使用 `tests/fixtures/mixed.json` 的合成数据，由程序自身的 `--dump-menu` 离屏渲染得到；真实菜单会根据本机 Tailscale 状态实时生成。

## 为什么自己写

- Tailscale 官方 Windows 客户端（1.106.x，含新版窗口 UI 与旧托盘菜单）只显示 Connected / 在线设备与 IP，不显示每个对端的 `direct / relay`；官方文档给出的办法是命令行 `tailscale status` 或 `tailscale ping`。
- 查到的第三方项目都不对口：
  - `C10udburst/tailscale-systray`：跨平台托盘，但设备列表只列名称并点击打开管理台，不解析 `CurAddr / Relay / PeerRelay`，不显示直连/中转。
  - `lij768423-svg/meshatlas`：网页 HUD 拓扑看板，不是任务栏程序。
  - `NotAShelf/tailray`：Linux 托盘。
- 因此本项目用 Windows 自带的 .NET Framework 4.x（WinForms）实现，不依赖额外运行库：单个几十 KB 的 exe，无需安装、无需管理员权限、不修改 Tailscale 配置。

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

- **每 2 秒自动刷新**（可用 `--interval` 调整），调用只读命令 `tailscale status --json`，不联网、不修改任何设置。
- **悬浮提示**：鼠标停在托盘图标上即可看到汇总与在线设备路径（受 Windows 63 字符限制，最多显示前几台）。
- **左键/右键菜单**：
  - 顶部汇总：在线数、直连数、中转数、待连接数。
  - 在线设备列表：中转设备排在最上面（橙色圆点），然后是直连（绿色圆点）、等待连接（蓝色圆点）；每项显示 `设备名 · 直连 (P2P)` / `中转 (DERP hkg)` / `中转 (对等中继 100.64.0.9)` 等。
  - 悬停设备项可看 IP、系统、对端地址/中继、收发流量；**点击设备项复制其 Tailscale IP**。
  - `离线设备 (N)` 子菜单：显示离线设备与最后在线时间，同样可点击复制 IP。
  - `立即刷新`、`复制本机 IP`、`打开 Tailscale 管理台`、`开机自动启动`、`连接变化通知`、`退出`。
- **状态变化气泡通知**（可在菜单关闭）：
  - 直连 → 中转：警告“回退为中转”。
  - 中转 → 直连：提示“已切换为直连”。
  - 等待连接 → 直连/中转、DERP/对等中继路径变化也会提示。
  - 程序启动、Tailscale 重启、读取失败或电脑休眠超过阈值后会重置基线，不会误报。
- **开机自启开关**：菜单勾选后写入当前用户的 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\TailscalePeerTray`，指向当前 exe 的完整路径；移动 exe 后重新勾选即可。默认不开启，不主动改注册表。
- 仅使用当前用户权限，不需要管理员；单实例运行。

## 使用方法

1. 直接双击运行 [dist/TailscalePeerTray.exe](dist/TailscalePeerTray.exe)（仓库已包含编译好的成品，约 72 KB）。
2. 新出现的图标通常位于右下角任务栏的 `^`（隐藏的图标）面板中；把它拖到任务栏上即可常显（或到“设置 → 个性化 → 任务栏 → 其他系统托盘图标”里打开）。
3. 左键或右键点击图标查看状态。Windows 11 的托盘菜单默认在鼠标或图标附近弹出。
4. 需要开机自启时，在菜单里勾选 `开机自动启动`。

当前已验证环境：Windows 11 x64、Tailscale 1.106.6、.NET Framework 4.8、96 DPI。

## 直连 / 中转的判定规则

Tailscale 的状态结构里同时有 `CurAddr`（当前直连端点）、`Relay`（对端归属的 DERP 区域，离线或直连时也可能有值）和 `PeerRelay`（对等中继地址），不能只看 `Relay`。本程序的规则与 `tailscale status` 的展示逻辑保持一致：

1. `Online == false` → **离线**（即使 JSON 里存在 `Relay` 也不计为中转）。
2. `CurAddr` 非空 → **直连（P2P）**。
3. `PeerRelay` 非空 → **对等中继**。
4. `Relay` 非空，且 `Active == true` 或已产生过流量（`TxBytes/RxBytes != 0`）或已有 WireGuard 握手 → **DERP 中转**（区域码如 `hkg`、`tok` 直接显示）。
5. 设备在线，但没有任何连接端点、流量或握手 → **等待连接**（`Pending`）。

注意：Tailscale 只有在对端之间真正建立过数据会话后才会报告路径。设备刚上线但双方从未通信时，可能先显示“等待连接”；任意发起点流量（`tailscale ping`、访问其共享/服务）后路径就会出现。状态来自本机视角，表示“本机到该对端的路径”，不代表该设备与其他设备之间的路径。

## 命令行选项

| 选项 | 说明 |
| --- | --- |
| `--interval <毫秒>` | 状态刷新间隔，默认 `2000`，范围 500–60000 |
| `--tailscale <路径>` | 指定 `tailscale.exe`；默认依次查找环境变量 `TAILSCALE_EXE`、`%ProgramFiles%\Tailscale`、`%ProgramFiles(x86)%\Tailscale`、`%LOCALAPPDATA%\Tailscale`、`PATH` |
| `--status-file <JSON>` | 不调用 CLI，读取指定状态文件（预览/测试用；此模式下隐藏开机自启项） |
| `--dump-menu <PNG>` | 读取一次状态后把菜单离屏渲染为 PNG 并退出（测试用，可独立使用或配合 `--status-file`） |
| `--help` | 显示帮助 |

## 构建与测试

需要 Windows 自带的 .NET Framework 4.x 编译器 `%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe`（Windows 10/11 默认存在），无需 Visual Studio 或额外 SDK。

```bat
build.cmd
```

生成：

- `dist\TailscalePeerTray.exe`：托盘程序（`/target:winexe`，图标来自 `assets\app.ico`）
- `build\StatusTests.exe`：解析/分类/通知/提示图的单元测试
- `build\IconPreview.exe`：图标预览与 `app.ico` 生成工具
- `docs\icon-preview-dark.png`、`docs\icon-preview-light.png`、`docs\app-icon.png`、`assets\app.ico`

```bat
test.cmd
```

会先构建，再运行 `build\StatusTests.exe tests\fixtures`（当前 114 项断言，覆盖直连、DERP、对等中继、混合、无在线设备、仅离线、Pending、Stopped/NeedsLogin、非法 JSON、提示图 63 字符上限、状态变化检测、字节格式化等）。

重新生成菜单预览：

```bat
dist\TailscalePeerTray.exe --status-file tests\fixtures\mixed.json --dump-menu docs\menu-preview.png
```

## 项目结构

```
src/
  StatusModel.cs      状态模型、JSON 解析、分类汇总、提示文本、变化检测
  TailscaleClient.cs  查找并调用 tailscale.exe（带超时），或读取 --status-file
  IconFactory.cs      动态绘制托盘图标、菜单圆点、app.ico
  TrayApp.cs          NotifyIcon、菜单、轮询、通知、自启/通知开关
  Program.cs          参数、DPI、单实例、入口
  app.manifest        asInvoker + 系统 DPI 感知
tests/
  StatusTests.cs      单元测试
  IconPreview.cs      图标预览与 ICO 生成
  fixtures/*.json     合成状态数据与坏数据
docs/                 预览图
assets/app.ico        应用图标
dist/                 编译产物 exe
```

## 已知限制

- 仅支持 Windows 10/11；其他系统请使用对应平台的托盘工具或 `tailscale status`。
- 图标以字母 `P`（P2P）/`R`（Relay）区分，详细路径请看菜单/悬浮提示。
- 托盘图标状态是聚合结果：只要存在任意一台中转设备，图标就带橙色；具体是哪台看菜单（中转设备排在最前）。
- 悬浮提示固定上限 63 字符；设备较多时只显示部分设备并带 `, +N`，完整列表在菜单中。
- 读取依赖 `tailscale status --json` 的字段（`Online / Active / CurAddr / Relay / PeerRelay / TxBytes / RxBytes / LastHandshake`）；若未来 Tailscale 改动 JSON 字段，最坏情况会降级为“等待连接”，不会误报为直连或中转。
- exe 未做代码签名，首次运行可能触发 SmartScreen 提示；可自行用 `build.cmd` 从源码构建。
- 本项目为非官方工具，与 Tailscale Inc. 无关。

## 参考

- [Tailscale CLI 文档（status / --json）](https://tailscale.com/docs/reference/tailscale-cli)
- [Tailscale Connection types 文档](https://tailscale.com/docs/reference/connection-types)
- [Tailscale 1.106 Windows 新版 UI 介绍](https://tailscale.com/blog/windows-gui-features-1106)
- [C10udburst/tailscale-systray](https://github.com/C10udburst/tailscale-systray)
- [lij768423-svg/meshatlas](https://github.com/lij768423-svg/meshatlas)
