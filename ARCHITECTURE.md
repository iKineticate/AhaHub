# AhaHub 架构与开发指南

> 面向开发/维护的内部文档：代码怎么分层、启动和一次点击经过哪些路径、哪些约定是踩过坑之后定下来的。
> 面向使用者的说明在 [`README.md`](README.md) / [`README-zh.md`](README-zh.md)。改动代码结构时，请顺手同步本文和 README 的 Project layout。

## 一页速览

- **AhaHub** 是一个 Windows 桌面常驻 HUD：一个 Slint 窗口贴在主屏幕右边缘显示一列按钮；点击按钮去操作**当前前台窗口**（置顶、最大化、透明、Overlay 穿透……），或启动程序、打开设置。
- **一个进程、一个 exe**：UI 线程跑 Slint/winit 事件循环；置顶边框跑在**独立的 border 线程**（自带消息泵和 Direct2D 渲染目标）；设置窗口是同一 UI 线程上的第二个 Slint 窗口。
- 单实例由全局互斥量 `Global\ahahub` 保证。启动时如果当前进程没有 UIAccess，会先**用 Winlogon 令牌重启自己**，换取"超级置顶"（能盖过全屏/其他置顶窗口）。
- 技术栈：Rust 2024、Slint 1.19.1（winit 后端 + femtovg 渲染，`raw-window-handle-06`）、`windows` 0.101、`rust-i18n`、`serde` + `toml`、`strum`、`anyhow` + `log`/`env_logger`。
- 入口：[`src/main.rs`](src/main.rs) 的 `main()`。

## 目录结构

```
ahahub/
├─ Cargo.toml / Cargo.lock / build.rs
├─ README.md / README-zh.md / ARCHITECTURE.md / LICENSE
├─ assets/
│  ├─ logo.ico                 应用/窗口图标（16–256）
│  ├─ logo.png                 256px，UI 内使用（About 页 / 标题栏）
│  ├─ ahahub.exe.manifest      Common-Controls 6 清单（无 DPI 声明，DPI 由 winit 设置）
│  └─ ahahub.exe.manifest.rc   资源脚本：图标 + 清单 + 版本信息
├─ locales/
│  ├─ en.yml                   英文（源语言，fallback）
│  └─ zh-CN.yml                简体中文
├─ ui/
│  ├─ main.slint               HUD 窗口：布局、按钮模型、测量、入场
 │  ├─ button.slint             HoverButton 行组件：光晕、标签、徽标、悬停、入场动画
│  ├─ settings.slint           设置窗口：导航、各设置页、About
│  └─ theme.slint              OKLCH 渐变引擎 + 5 套配色（Theme global）
└─ src/
   ├─ main.rs                  启动编排、回调接线、启动预定位、run
   ├─ slint_window.rs          Slint 窗口 → HWND（唯一入口）
   ├─ i18n.rs                  语言表与 rust-i18n 封装
   ├─ grain.rs                 细颗粒噪声贴图（Grain 风格）
   ├─ fluid.rs                 逐像素翡翠鎏金流体纹理（Gilded 风格，CPU 生成）
├─ launcher/                 启动外部程序 / 打开 URL（mod.rs、terminal.rs、remote_desktop.rs）
   ├─ app/
   │  ├─ mod.rs                claim_single_instance（互斥量与 UIAccess 的顺序）
   │  ├─ single_instance.rs    全局互斥量
   │  └─ uiaccess.rs           Winlogon 令牌 → UIAccess → 以新令牌重启自身
   ├─ hud/                     HUD 的数据、布局与动画
   │  ├─ mod.rs                停靠、DPI、屏幕尺寸
   │  ├─ buttons.rs            ButtonId、Action、label/badge 翻译、run() 映射
   │  ├─ rows.rs               ButtonDef → Slint 行数据
   │  ├─ flow.rs               动画时钟：flow 定时器 + 可配置帧率的流体定时器
   │  ├─ glow.rs               光晕遮罩（按物理分辨率生成）
   │  ├─ region.rs             窗口区域：仅按钮 + 光晕余量可命中（空白处鼠标穿透）
   │  ├─ wiring.rs             Slint 行布局 → 宽度排序、光晕遮罩、窗口区域
   │  └─ actions.rs            点击后的动作执行（窗口操作、启动器）
   ├─ settings/
   │  ├─ mod.rs                设置窗口：创建、填充、回调、激活
   │  └─ config.rs             配置模型 + 全局状态 + sanitize + TOML 读写
   ├─ keycast/mod.rs           键显窗口（占位，目前只有文档）
   └─ window/                  对 Win32 窗口的操作
      ├─ mod.rs                面向"焦点窗口"的操作入口、process_id
      ├─ target.rs             当前焦点窗口
      ├─ focus.rs              记录 / 恢复前台窗口
      ├─ size.rs               Normal / Maximized / Fullscreen 判定
      ├─ topmost.rs            置顶状态
      ├─ maximize.rs           最大化 / 缩到百分比并居中
      ├─ transparent.rs        透明度循环 + 分层窗口兼容守卫
      ├─ overlay_mode.rs       Overlay 模式（穿透 + 透明度 + 置顶）状态与还原
      ├─ overlay_window.rs     我们自己的窗口样式（HUD/keycast）与 keep_on_top
      ├─ click_through.rs      WS_EX_LAYERED | WS_EX_TRANSPARENT
      ├─ layered.rs            WS_EX_LAYERED 记账（谁加的、哪个进程）
      └─ border/
         ├─ mod.rs             边框线程、跟踪列表、四个带状窗口、z 序
         ├─ window.rs          边框窗口类与分层窗口
         ├─ render.rs          Direct2D → DIB（逐像素 alpha）+ 设备丢失重建
         └─ colors.rs          OKLCH 色轮取色
```

## 模块地图（思维导图）

```mermaid
mindmap
  root((AhaHub))
    UI Slint
      main.slint HUD 布局与测量
      button.slint 行组件与光晕
      settings.slint 设置窗口
      theme.slint OKLCH 渐变
    Rust 代码
      main.rs 启动编排与回调接线
      hud 按钮模型 光晕 定位 动作 定时器
      window Win32 窗口操作
      settings 设置窗口与配置
      app 单实例与 UIAccess
      launcher 启动外部程序
      i18n 多语言
      slint_window 句柄桥
    Win32 机制
      border 独立线程
      overlay_window 窗口样式
      目标窗口状态修改与还原
    数据与资源
      config.toml
      locales yml
      assets 图标与清单
```

> 如果 GitHub 不渲染上面的 `mindmap`（取决于其 Mermaid 版本），下面这份树形列表是等价内容：

```
AhaHub
├─ UI (Slint)
│  ├─ main.slint       HUD 布局 / 按钮模型 / 宽度测量 / 入场
│  ├─ button.slint     行组件：光晕、标签、徽标、悬停、入场动画
│  ├─ settings.slint   设置窗口（导航 + 9 个页面 + 小组件）
│  └─ theme.slint      OKLCH 渐变引擎 + 5 套配色
├─ Rust
│  ├─ main.rs          启动编排、回调接线、预定位、run
│  ├─ hud             （buttons / rows / glow / region / actions / flow / wiring / mod：定位）
│  ├─ window          （目标窗口操作 + 边框）
│  ├─ settings        （窗口 + config）
│  ├─ app             （单实例 + UIAccess）
│  ├─ launcher（mod / terminal / remote_desktop） / i18n / slint_window / keycast(占位)
├─ Win32 机制
│  ├─ border 线程（四带窗口 + D2D + 逐像素 alpha）
│  ├─ overlay_window（HUD/keycast 窗口样式 + keep_on_top）
│  └─ 目标窗口状态修改与还原（穿透 / 透明度 / 置顶）
└─ 数据与资源
   ├─ config.toml（%APPDATA%\ahahub\）
   ├─ locales/*.yml
   └─ assets/（图标、清单、版本信息）
```

## 架构总览

```mermaid
flowchart TD
    main["main.rs<br/>启动编排 + 回调接线 + run()"] --> app["app<br/>单实例 / UIAccess 重启"]
    main --> cfg[("config.rs<br/>LazyLock RwLock Config")]
    main --> ui["Slint MainWindow (HUD)"]
    main --> sv["settings 控制器<br/>（main 内的设置窗口生命周期）"]
    main --> flow["hud::flow<br/>FlowClock + 渐变/流体定时器"]
    flow --> ui
    main --> wiring["hud::wiring<br/>宽度排序 / 光晕 / 窗口区域"]
    wiring --> ui
    ui -->|"on_button_clicked(code)"| actions["hud::actions::run"]
    actions -->|"主题 / 启动器 / Quit"| theme["Theme global / launcher / quit_event_loop"]
    actions --> win["window::*<br/>面向焦点窗口的操作"]
    win --> ow["overlay_window<br/>HUD 样式 + keep_on_top"]
    win --> ops["topmost / maximize / transparent<br/>overlay_mode / click_through / layered"]
    win --> border["border 线程<br/>独立消息泵 + Direct2D"]
    win --> sw["slint_window::to_hwnd"]
    ui --> sw
    sv --> settings["settings::open<br/>SettingsWindow + 回调"]
    settings -->|"setting-changed / reset"| cfg
    settings -->|"on_changed"| main
    cfg -->|"每帧读取"| border
    cfg -->|"每帧读取"| actions
```

## 启动流程

1. `env_logger` 初始化（debug 有控制台；release 无控制台）。
2. `app::claim_single_instance()`：
   - 先 `SingleInstance::new()` 拿 `Global\ahahub` 互斥量；
   - `check_for_ui_access()`：没有 UIAccess 时先 **`guard.release()`**（释放互斥量，否则子进程拿不到），再 `prepare_uiaccess_token()`：
     - 枚举会话内 Winlogon 进程 → 复制其令牌 → `SetThreadToken(None, Some(system_token))` 模拟 Winlogon；
     - 复制自身进程令牌并 `SetTokenInformation(TokenUIAccess)`；
     - `CreateProcessAsUserW` 用**自己的可写命令行缓冲**启动自身，然后 `ExitProcess(0)`；
     - 失败时 `ImpersonationGuard` 的 Drop 会 `SetThreadToken(None, None)` 恢复线程身份，主线程继续运行（无 UIAccess，HUD 仍可用）；
   - 子进程重新拿互斥量；若没发生重启（已具备 UIAccess 或失败），就重新 `SingleInstance::new()` 拿锁（父进程此前已释放）。
3. `i18n::set_language(&config.language)`。
4. `focus_before_hud = window::focus::foreground_window()`（HUD 首次显示会激活一次，之后要还焦点）。
5. `MainWindow::new()` 创建 Slint 窗口（此时**原生窗口尚未创建**）；设置 `Theme.scheme`。
6. 构建按钮：`hud::sorted_buttons()`（按文本视觉宽度粗排）→ `hud::to_row` → `buttons` 模型；`glow-masks` 模型初始为空。
7. 注册 `on_button_measured`：所有按钮回报宽度后按实测宽度降序排序、重建 `buttons` 与光晕遮罩、设置 `widest-button`，并在 **16 ms 后** `ensure_docked`（窗口宽度刚变化，右边缘要在同一帧对齐）。
8. 创建设置窗口槽位 `Rc<RefCell<Option<SettingsWindow>>>`。
9. 启动背景动画定时器：`hud::flow::start_flow_timer` 驱动 `flow-time`（`FlowClock` 按“真实经过时间 × 当前速度”累计，改速度只影响之后的增速、不跳相位；在 `FLOW_WRAP = 2340 s` 处回绕，传给 Slint 的 f32 始终较小；FPS 用 `Duration::from_nanos(1e9 / fps)` 精确设间隔，变化时 `Timer::set_interval` 原地改间隔，不重建回调、不丢时钟状态）。`hud::flow::start_fluid_timer` 另起一个按 `hud.fluid_fps`（默认 10、1–30）触发的定时器生成 Gilded 流体纹理。两个计时器只读取缓存的 `HudSettings`（设置窗口变更回调里刷新），不再每 tick 克隆整个 `Config`。
10. 注册 `on_button_clicked`：`ButtonId::from_code` → `hud::actions::run`；`OpenSettings` 由 `main` 里的设置窗口生命周期处理（见下）。
11. 定时器：`setup` 每 8 ms 轮询 `to_hwnd`（最多 60 次，拿到句柄立刻 `make_overlay`、设空区域、`dock_right`、恢复焦点，并在窗口真正出现后启动 300 ms 的 `reveal`（`show_in = true` 播放入场动画））；`measure` 150 ms（`measure-tick = 1` 触发测量）；周期定时器 `redock` 250 ms（释放隐藏的设置窗口、scale 变化重建遮罩、`ensure_docked`、`keep_on_top`）。入场期间按钮的 `TouchArea` 关闭（`enabled: enter-opacity >= 0.98`），不可见按钮不会响应点击。
12. **启动预定位**：在 `ui.run()` 之前用 `ui.get_startup_width()/height()`（`main.slint` 暴露的布局绑定，首次布局前可读）和 `hud::primary_screen_size()` / `system_dpi_scale()` 算出物理坐标，`ui.window().set_position(PhysicalPosition)`。winit 创建窗口时直接按这个位置建，第一帧可见时就在右边，不再先在默认位置闪一下。
13. 注册 `ui.window().on_close_requested`：HUD 收到关闭请求（外部 `WM_CLOSE` 等）时先 `window::release_overlay()` 再 `quit_event_loop()`（设置窗口还开着时事件循环不会自己结束，所以不能只依赖 `run()` 返回）。随后 `ui.run()?`（show + 事件循环），返回后再 `window::release_overlay()` 作最后兜底。

## 核心数据流

### 按钮宽度 → 排序 → 光晕

```mermaid
flowchart TD
    A["MainWindow 创建<br/>widest-button = 200px（初始估计）"] --> B["150 ms：measure-tick = 1"]
    B --> C["每个 HoverButton 回报<br/>button-measured(code, width)"]
    C --> D{"measured_by_code<br/>是否覆盖全部按钮？"}
    D -->|否| C
    D -->|是| E["ordered_by_width<br/>按宽度降序"]
    E --> F["重建 buttons 模型"]
    E --> G["glow_masks(ordered, widths, scale)"]
    E --> H["widest-button = 最大宽度"]
    F --> UI["Slint 重排 / 重绘"]
    G --> K["glow-masks 模型"] --> UI
    H --> I["窗口宽度变化"] --> J["16 ms 后 ensure_docked<br/>右边缘对齐"]
```

- 语言切换时 `on_changed` 会清空 `measured_by_code`、重置 `width_sort_done`、重建 rows，并在 **80 ms 后** bump `measure-tick` 重新测量（新行布局完成后再触发，否则只看到初始值）。
- `redock` 每 250 ms 比较 `ui.window().scale_factor()`；变了（窗口换到别的 DPI 的显示器 / 系统缩放变化）就按新 scale 重建全部光晕遮罩（逻辑宽度不变）。

### 一次点击

```mermaid
sequenceDiagram
    participant W as 目标窗口（前台）
    participant H as HUD Slint 窗口
    participant M as main / hud::actions
    participant Win as window::*
    W->>M: 焦点窗口（HUD 带 WS_EX_NOACTIVATE，永不抢焦点）
    H->>M: on_button_clicked(code)
    M->>M: ButtonId::from_code → actions::run(id, ui, settings_slot)
    alt 窗口 / 启动器 / 主题类动作
        M->>Win: toggle_topmost / maximize / cycle_transparency / toggle_overlay
        Win->>W: Win32 修改（先记录原状态）
        Win-->>M: 结果 → 日志
    else OpenSettings
        M->>M: 创建 / 替换 SettingsWindow（settings::open）
    end
```

- `actions::run` 返回 `Outcome::OpenSettings` 时，`main` 里处理设置窗口（一次只允许一个；旧的先 `hide`）。
- 窗口类操作统一走 `window::*_of_focused_window`：取当前前台窗口 → 执行 → HUD `keep_on_top`（先把 HUD 顶回最上层，见 `apply_to_focused_window`）→ 把焦点还给原窗口（`focus::restore_foreground`）。

### 设置变更

```mermaid
flowchart TD
    U["设置窗口控件<br/>setting-changed(name, value)"] --> S["settings::config::set<br/>set → sanitize → save → 返回快照"]
    S --> L{"name 是 language？"}
    L -->|是| I["i18n::set_language"]
    L -->|否| F
    I --> F["fill(window, &config)<br/>回写控件值 + 当前语言文案"]
    F --> C["调用方 on_changed"]
    C --> R{"语言变了？"}
    R -->|是| RB["清空测量、重建 rows、<br/>80 ms 后 bump measure-tick"]
    R -->|否| T
    RB --> T["设置 Theme.scheme"]
    T --> D["ensure_docked（边距可能变了）"]
```

- `reset_requested` 走同样路径：`config::reset()` → `set_language` → `fill` → `on_changed`。
- 设置窗口的关闭：**Close 按钮** → `on_close_requested` 回调 → `hide()` + `on_closed` → `main` 的 release 闭包在 **1 ms 后**把槽位置 `None`（不能在回调内部 drop 窗口，它还在自己的事件处理里）；**标题栏 X** 只被 Slint 隐藏、不通知 Rust → 250 ms 的 `redock` 定时器发现 `!window.window().is_visible()` → 槽位置 `None`。两种路径都会释放窗口及其 GPU 资源。

## 功能对照表

| HUD 按钮 | 动作 | 主要模块 | 备注 |
| --- | --- | --- | --- |
| Window · Top | 切换焦点窗口置顶 + 边框 | `window/mod::toggle_topmost_of_focused_window`、`topmost.rs`、`border/` | 已经最大化/全屏（填满屏幕）的窗口拒绝"置顶"；取消置顶总是允许；Overlay 模式下拒绝（先退出 Overlay） |
| Window · Maximize | 最大化；已最大化则缩到配置百分比并居中 | `window/maximize.rs`、`size.rs` | 填满屏幕的窗口跳过 |
| Window · Transparent | 透明度循环（100% → 高步 → 低步 → 100%） | `window/transparent.rs` | 对逐像素分层（`UpdateLayeredWindow`）窗口跳过并报错，不破坏其渲染 |
| Window · Overlay | 穿透 + 透明度 + 置顶（无边框），再次点击退出 | `window/overlay_mode.rs`、`click_through.rs`、`layered.rs` | 同时只有一个 overlay 窗口；只撤销自己加的东西；进程退出/窗口关闭时 `release_overlay()` |
| Window · Focus | 占位 | `hud/buttons.rs::run` → `Continue` | 只打 `[action]` 日志 |
| Terminal | 打开设置里选择的默认终端；自动模式优先 Windows Terminal，其次本机已安装的第三方终端，最后经典系统控制台 | `launcher/terminal.rs`、`settings/config.rs`、`ui/settings.slint` | 配置键 `hud.terminal`（`auto` / `wt` / `alacritty` / `rio` / `warp` / `hyper` / `wezterm` / `tabby` / `terminus` / `conemu` / `cmder` / `mobaxterm` / `gitbash` / `system`）；设置窗口 Terminal 页列出“自动 + 本机已安装终端 + 系统控制台”；`auto` 或所选终端未安装时按 `wt.exe` → `THIRD_PARTY_TERMINALS`（先查 PATH 再查常见安装路径）→ `pwsh.exe` / `powershell.exe` / `cmd.exe`（新控制台窗口）回退 |
| Explorer | 打开资源管理器 | `launcher/mod.rs` | `explorer.exe` |
| TaskMgr | 打开任务管理器 | `launcher/mod.rs` | `taskmgr.exe` |
| Remote Desktop Client | 打开远程桌面连接；默认自动连接上次保存的计算机 | `launcher/remote_desktop.rs` | 读取 `HKCU\Software\Microsoft\Terminal Server Client\Default` 的 `MRU0`（缺省回退 `Documents\Default.rdp` 的 `full address`），自动连接时 `mstsc.exe /v:<host>`；`hud.remote_auto_connect = false` 时只启动 `mstsc.exe`。同一目标的 mstsc 窗口仍开着时再点击只把该窗口提到前台：`LAST_RDP_LAUNCH` 保存子进程句柄与目标，`try_wait` 判活、按 pid 找可见顶层窗口；不会重复发起连接 |
| Settings | 打开设置窗口 | `settings/mod.rs`、`settings/config.rs` | 见"设置窗口生命周期" |
| Keycast | 占位 | `hud/buttons.rs` | `keycast/` 目前只有设计说明 |
| Hide | 占位 | `hud/buttons.rs` | 只打日志 |
| Exit | 释放 overlay、退出事件循环 | `actions.rs::Quit` | `ui.run()` 返回后再 `release_overlay()` 兜底 |

## 关键设计决策与注意事项

### 1. 逻辑像素 vs 物理像素（最容易写错的地方）

- **Slint 的 `px` 是逻辑像素**：`ui/*.slint` 里的尺寸全部不乘 scale，Slint 按窗口 `scale_factor` 换算；窗口被拖到不同缩放显示器上会自动重排。
- **Win32 API 用物理像素**：`GetWindowRect`、DWM 的 `EXTENDED_FRAME_BOUNDS`、`SetWindowPos`、`SetWindowRgn`、`UpdateLayeredWindow` 都是物理像素。
- 换算集中在 [`src/hud/mod.rs`](src/hud/mod.rs)：`dpi_scale(hwnd)`（`GetDpiForWindow / 96`）、`system_dpi_scale()`（`GetDpiForSystem / 96`，主屏缩放）、`primary_screen_size()`（返回物理像素；线程未 DPI aware 时把 `GetSystemMetrics` 的逻辑值乘系统 DPI）、`docked_position()`、`place_right()`。
- 边框（[`window/border`](src/window/border/mod.rs)）里：配置的 thickness/radius 是**逻辑值**，乘目标窗口的 `GetDpiForWindow/96` 变成物理像素再画；几何来自 DWM 物理矩形。
- 配置里 `border.thickness/radius`、`hud.screen_margin` 是**逻辑像素**；光晕遮罩是**按物理分辨率生成的位图**（`make_glow_mask(width_logical, scale)`），UI 仍按逻辑尺寸显示。
- 新增界面/尺寸时：`.slint` 里写逻辑像素；Windows 边界处才换算；不要手写 `* 1.5` 之类的魔法数。

### 2. 启动定位（不能闪到左边）

- 窗口在 `MainWindow::new()` 时**尚未创建 winit 窗口**（`to_hwnd` 失败、`ui.window().size()` 为 0、`scale_factor` 为 1）；它在 `ui.run()` 里才创建，并会直接采用之前 `set_position` 记录的坐标（Slint 的 winit 后端在窗口不存在时把位置存进 attributes）。
- `main.slint` 暴露 `out property <length> startup-width: self.width; startup-height: self.height;` 供 Rust 在首次布局前读出逻辑尺寸。
- 预定位在 `ui.run()` 之前；`setup` 50 ms 定时器里的 `make_overlay + dock_right` 保留作兜底（预定位失败/尺寸偏差时仍会纠正）。
- 宽度测量完成后（`widest-button` 变化）16 ms 内 `ensure_docked`，避免 250 ms 定时器前整列错位。
- 不要试图在 show 之前做 `make_overlay`：那时句柄还不存在；现在仍由 50 ms 定时器应用样式（HUD 显示时会先激活一次，随后 `restore_foreground` 还焦点）。

### 3. 设置窗口生命周期（内存）

- 设置窗口每次打开都**新建** `SettingsWindow`，关闭后释放（标题栏隐藏 → 250 ms 轮询发现 → 槽位置 `None`；Close 按钮 → 1 ms 延迟 drop）。不要把它改成常驻——之前测过，释放后能回收约 27 MB 窗口内存。
- 不要在窗口自己的回调里直接 drop 它（窗口还在处理该事件）。
- `settings::open(on_changed, on_closed)` 的两个回调由 `main` 持有：`on_changed` 负责把配置应用到 HUD（scheme、语言重建、重新停靠），`on_closed` 负责释放。

### 4. 跨进程窗口状态（审阅后加的保护，别删）

- **先保存、后修改、只还原自己的改动**：
  - `StyleSnapshot { layered, transparent }`：进入 Overlay 前两个扩展样式位的快照，退出时按快照恢复（窗口原本只有 `WS_EX_TRANSPARENT`、没有 `WS_EX_LAYERED` 时，HUD 加的 `WS_EX_LAYERED` 会被去掉，原透明位保留）；
  - `applied_alpha: Option<u8>`（逐像素分层窗口不改透明度，也就不还原）；
  - `topmost_added: bool`（窗口本来置顶就不去取消）。
- **分层窗口兼容**：`transparent::can_set_alpha()` —— 已有 `WS_EX_LAYERED` 的窗口必须 `GetLayeredWindowAttributes` 成功才允许 `SetLayeredWindowAttributes`；`UpdateLayeredWindow` 逐像素窗口会失败，跳过（否则会破坏它的渲染，直到样式被清除重设）。判断“HUD 是否还需要 `WS_EX_LAYERED`”时（`layered::release_if_unused`）看的是 Overlay 是否仍在该窗口生效（`overlay_mode::is_active`，无锁原子镜像），而不是直接看 `WS_EX_TRANSPARENT` 位——预存透明位的窗口不会让分层样式残留。
- **HWND 复用**：保存的 HWND 用 `window::process_id(hwnd)` 记录所属进程，操作前重新校验（`Overlay.process_id`、`border::TrackedWindow.process_id`、`layered::LayeredWindow.process_id`）。
- **退出兜底**：Quit 按钮里 `release_overlay()`；HUD 的 `on_close_requested` 里先 `release_overlay()` 再 `quit_event_loop()`（设置窗口还开着时也可靠）；`ui.run()` 返回后再 `release_overlay()` 作最后兜底（例如 `taskkill`/异常结束路径）。
- **HUD 永不抢焦点**：所有窗口动作都通过 `window::target::focused_window` 取当前前台窗口；操作后 `focus::restore_foreground`。
- Overlay 入口检查：如果窗口处于 Overlay 模式，Top 按钮拒绝置顶（否则 topmost 状态会和 Overlay 冲突）；同一时间只允许一个 Overlay 窗口。

### 5. 边框（独立线程）

- 四个细长**带状窗口**（top/bottom/left/right）而不是一个整窗透明的覆盖窗口：DWM 只在内容变化的区域重新合成，整窗 30 Hz 透明窗口会白白消耗 GPU。
- 每个带窗口是 `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 的 popup，用 Direct2D 渲染到 DIB（逐像素 alpha）再上传；z 序放在目标窗口**正下方**（`SetWindowPos(band, target, ...)`）。
- 线程状态：`BORDER_THREAD: Mutex<Stopped|Running>` + `BorderThreadExit` 守卫；spawn/初始化失败会复位为 `Stopped`，下次 `attach` 重试。**空闲退出**：没有跟踪窗口且 `borders` 为空时，在 `BORDER_THREAD` 锁内复查 `TRACKED_WINDOWS` 为空后置 `Stopped`、`UnhookWinEvent` 并返回，线程/工厂/钩子不再常驻；`attach` 先入列再检查状态，线程退出后再次 `attach` 会起新线程。
- 窗口类是进程级的、不注销：线程重启时 `register_class()` 容忍 `ERROR_CLASS_ALREADY_EXISTS`，其余错误照常上报。
- 跟踪列表 `TRACKED_WINDOWS: Vec<TrackedWindow { address, process_id }>`；每 tick 用 `is_current()`（IsWindow + pid）清理失效/被复用的地址；`detach` 先隐藏带窗口再取消置顶。
- 位置跟随意会通过 `SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE)`（出上下文、在本线程消息泵上投递）+ 重绘 tick（`border.frame_ms`，默认 33 ms，可设 8–200）。tick 按 `next_tick` 调度（`next_tick += tick`，超时一整个周期时才重新对齐），平均周期等于 `frame_ms`（原来从处理完之后再等一个完整 tick，实际约 tick + 处理耗时）。
- Direct2D 设备丢失（`D2DERR_RECREATE_TARGET` / `DXGI_ERROR_DEVICE_REMOVED` / `RESET`）会重建渲染目标并重画；`Renderer::new` 失败时清理 DC/位图。绘制失败/恢复日志按 band 单独记（`Band.failure_logged`），一个带失败不会吞掉另一个带的日志。
- 每个带窗口的区域（`apply_band_region`）检查 GDI 区域创建/合并/`SetWindowRgn` 全部失败路径并释放，失败会记录警告；圆角半径先统一夹到 `min(radius, height/2)`，带布局、绘制和区域用同一个值（极小目标窗口不再出现形状不一致）。
- 按**虚拟屏幕**（全部显示器）范围裁剪（`SM_XVIRTUALSCREEN` 等，保证最大化窗口的边框也留在屏幕内）；多显示器不同 DPI 时每 tick 重读目标 DPI 和 DWM 物理边界。

### 6. UIAccess 重启（超级置顶）

- 顺序：先拿互斥量 → 需要重启则**先释放** → `prepare_uiaccess_token` → 子进程重新拿互斥量；失败/无需重启则重新 `SingleInstance::new()`。
- 模拟 Winlogon 身份是**必须**的（设置 UIAccess 标志和 `CreateProcessAsUserW` 需要相应权限），所以用 `ImpersonationGuard` 保证所有错误路径都 `SetThreadToken(None, None)`；恢复失败直接 `abort()`（按 MS 文档建议，不能继续以 Winlogon 身份运行）。所有 `HANDLE` 用 `OwnedHandle` 统一关闭。
- Winlogon 枚举按会话过滤：不匹配/打不开/没有 SeTcbPrivilege 的候选跳过，成功即停；`Process32First` 与 `Process32Next` 正确遍历。
- `CreateProcessAsUserW` 的命令行必须传**可写副本**（`GetCommandLineW` 的缓冲区不能改）。
- 拿不到 UIAccess 只是降级（打 warn），HUD 继续跑。

### 7. 多语言

- `rust_i18n::i18n!("locales", fallback = "en")` 必须在 crate 根（`main.rs`）；`t!` 在 `locales/*.yml` 编进二进制。
- Slint 没有 `@tr` 集成，所有 UI 文案通过属性传入：`settings::fill()` 里 `t!(key)` 填 `[string]` 模型；HUD 行文案在 `hud::rows::to_row` 里每次重新查（所以切换语言后重建 rows 就能拿到新文案）。
- 加语言：`locales/<locale>.yml` + 在 `i18n::LANGUAGES` 注册；设置窗口的语言列表自动跟着它走。
- 按钮/徽标/设置页的 key 分别在 `hud/buttons.rs` 的 `label_key()/badge_key()` 和 `settings/mod.rs::fill()` 中对应。
- 渐变配色方案的显示名走 `theme.scheme.<id>`（`src/theme.rs::display_name`，随语言切换）；方案 id 本身不翻译。

### 8. 配置

- 全局 `CONFIG: LazyLock<RwLock<Config>>`；`get()` 返回快照（border 线程每 tick 读、动作执行时读）；`update(|c| ...)` 修改后 `sanitized()` + 写盘 + 返回快照；`set(name, value)` 是设置窗口用的字符串路由；`reset()` 回默认。
- `sanitized()`：浮点先 `is_finite()`（TOML 允许 `nan`/`inf`，`clamp` 不会处理它们）再 clamp；透明度两步保持 `low < high`；语言不在表里回退 `en`；`hud.scheme` 存方案 id 字符串（`aurora`/`candy`/`rosy-celestial`/`prism`/`pulse`），未知 id 回退 `aurora`，旧版数字在 `load()` 里迁移。
- 文件 `%APPDATA%\ahahub\config.toml`：缺失键用默认值（`#[serde(default)]`），未知键忽略；写盘走临时文件 + rename。
- **外部手改配置文件不会热重载**（只在启动时加载）；运行中改请走设置窗口。

### 9. 线程与锁

- UI 线程：所有 Slint 对象、窗口句柄操作（除边框线程）都在这里；Slint 回调是 `'static` 闭包，捕获 `Rc`/`Weak` 的 `MainWindow`。
- border 线程：只碰 Win32（自己的窗口类/消息泵/D2D）和 `config` 快照，**不碰任何 Slint 对象**。
- 共享状态：`config`（RwLock）、`border` 的静态 `Mutex`、`window::layered::ADDED`/`window::overlay_mode::ACTIVE`（另有 `ACTIVE_WINDOW` 无锁原子镜像，供样式释放判断）；没有跨线程的 Slint 访问。

### 10. 资源与清理

- `OwnedHandle`（uiaccess）、`Renderer` 的 Drop、`Border` 的 `destroy`、`SettingsWindow` 的延迟释放；COM 在 `remove_taskbar_button` 里按需 `CoInitializeEx`（S_FALSE / RPC_E_CHANGED_MODE 都无害）。
- 窗口样式修改后普遍用 `SetWindowPos(..., SWP_FRAMECHANGED | SWP_NOACTIVATE)` 刷新。
- 顶部 HUD 的 `keep_on_top` 先探测是否被盖住（z 序遍历，3 µs）再决定要不要 `SetWindowPos`（约 250 µs）。

### 11. HUD 空白区鼠标穿透（窗口区域）

- HUD 窗口和整列一样大（含上下 44px 留白、窄行左侧的空白），默认整块都接收鼠标。`hud::region` 用 **`SetWindowRgn`** 把窗口形状设为“每行按钮 + `GLOW_MARGIN`（32 逻辑像素光晕）”的并集：区域外的点击由系统交给下面任意进程的窗口，按钮（连同光晕）照常响应。每行是**圆角矩形**，外圆角取光晕外圆角 `CORNER_RADIUS + GLOW_MARGIN`（14 + 32 = 46 逻辑像素，`CreateRoundRectRgn` 的角直径 92×scale），所以光晕矩形四角那些透明像素也不再挡鼠标。
- 光晕必须算进区域：窗口区域**同时裁剪绘制**，只按按钮矩形设置会把光晕切出硬边（实测会切掉文字/光晕）。静止时区域就到这里（32px），**不含任何 hover 余量**。
- 首次测量前窗口没有可用的形状：`make_overlay()` 之后立刻给窗口设一个**空区域**（既不绘制也不挡鼠标），首次测量完成后的真实区域会替换它；GD region 创建/合并失败都会记录并放弃（不再把 NULL 区域交给 `SetWindowRgn`）。
- **hover 过渡期间区域取并集**：悬停行向左长 6px、命中区上下各扩 12px；其余行上下滑开 12px（`ease-out-back` 过冲约 10% ≈ 2px，动画 280 ms）。`main.slint` 的 `changed hovered-index` 通过 `hover-index-changed` 回调通知 Rust：先用 `region::apply_transition` 按**静止形状**给所有行上下各加 12+2、左加 6 的余量（覆盖任意新旧 hover 状态之间的全部行程，`hovered-index = -1` 的滑回同样处理），并用一个每次变化都重启的 320 ms `Timer` 在滑动结束后调用 `region::apply` 按当前悬停行恢复精确形状（上方行向上、下方行向下 12+2，悬停行左 6、上下 6/2+12）。所以静止时区域最小，只有 hover 变化的 ~320 ms 内命中区略大。只按新状态立即收紧会把还在旧位置回滑的行的外圈光晕切出硬边。
- 区域坐标是**窗口相对**的物理像素，不是屏幕坐标（传屏幕坐标会把整个窗口裁空）。矩形来自 `main.slint` 暴露的 `row-top / row-height / row-gap / row-right-inset / row-width-base` 和实测行宽（最宽在前），Rust 不重复布局常量。
- 重建时机：首次测量+排序完成（`button_measured` 排序回调）、语言切换（重建行 → 重新测量 → 同一个回调）、DPI/缩放变化（`redock` 定时器的 scale 分支）、hover 行变化（`hover-index-changed` 回调：先 `apply_transition`，320 ms settle 后 `apply`）与 `redock` 兜底。`row-width-base` 让窗口宽度变化不必等窗口真正 resize 就能算出按钮位置。
- 冒烟验证（临时脚本）：空白处点击落到下层其它进程窗口、按钮照常触发动作、清掉区域后恢复；`GetWindowRgn` 为 `COMPLEXREGION`，静止包围盒约 `(0,18)–(368,894)`、悬停 Settings 时约 `(0,0)–(368,915)`；圆角区域下 Region 四角的透明像素 `PtInRegion` 为 false；hover 时顶部光晕不再被切。
- **标题栏样式由 `make_overlay()` 负责**：winit 的无边框窗口在样式里仍留着 `WS_CAPTION | WS_BORDER`（靠 `WM_NCCALCSIZE` 去掉非客户区），激活或帧重算都可能把标题栏画出来。`make_overlay()` 在第一次 `SetWindowPos(SWP_FRAMECHANGED)` **之前**清掉 `WS_CAPTION | WS_BORDER | WS_THICKFRAME | WS_MAXIMIZEBOX`，并用 `GetWindowLongW` 读回校验（失败记录错误）；随后把 `DWMWA_NCRENDERING_POLICY` 设为 `DWMNCRP_DISABLED`，让 DWM 不再缓存/绘制该窗口的非客户区标题栏。`region::apply()` 只构建并设置区域，不碰窗口样式。
- **初始化尽量早**：`main.rs` 的 setup 不再固定等 50ms，而是每 8ms 轮询一次 `to_hwnd`（最多 60 次），拿到 HWND 立刻 `make_overlay()`（`WS_EX_NOACTIVATE` + `WM_MOUSEACTIVATE` 子类化 + 清样式 + `SWP_FRAMECHANGED` + `TOPMOST`）、`apply_click_through_region(&ui, &[])` 设空区域、再 `dock_right`，最后 `focus::restore_foreground`。
- **标题栏的其他复活路径**：winit 没有处理 `WM_MOUSEACTIVATE`，点击时 `DefWindowProc` 默认激活窗口（即使有 `WS_EX_NOACTIVATE`，实测点击后该窗口成了线程的活动窗口），Windows 随即在 `WM_NCACTIVATE` 时把标题栏画出来。`overlay_window::prevent_click_activation()` 在 `make_overlay()` 里子类化 HUD 窗口的 `WndProc`（其余消息用 `CallWindowProcW` 转发给 winit 原来的过程）：`WM_MOUSEACTIVATE` 返回 `MA_NOACTIVATE`（鼠标消息照常送到，但不激活）；`WM_NCACTIVATE` 直接返回 1，不让 `DefWindowProc` 在其它激活路径上绘制非客户区；`WM_STYLECHANGING` 在 winit 的 `WindowFlags::apply_diff` / `set_decorations` 整体重写样式时，从 `GWL_STYLE` 去掉标题栏/边框位，并对 `GWL_EXSTYLE` 强制保留 `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`、去掉 `WS_EX_APPWINDOW`。子类化记录 `PREVIOUS_WNDPROCS` 在窗口收到 `WM_NCDESTROY` 时清理，不再残留。
### 12. 主题配色 Global 是按窗口的

- Slint 的 `global`（`Theme`）**每个窗口一份**（生成的代码里每个窗口根组件各建一个 `SharedGlobals`），所以 HUD 的 `ui.global::<Theme>().set_scheme(...)` 不会自动带给设置窗口。设置窗口的 accent / 标题渐变同样读 `Theme.scheme`，必须显式同步：
  - `settings::fill()` 里按配置设置设置窗口的 `Theme.scheme`（打开、重置、设置变更、语言切换都会走它）；
- 在设置窗口里选方案：`setting-changed("hud.scheme", i)` → `fill()`（设置窗口）→ `on_changed`（HUD）。
  - Hub 页主题区先选「背景材质」列表（`hud.material`，默认 `gradient`）：`gradient`（流动 Slint 渐变，使用下面的配色方案和噪音风格）或 `gilded`（翡翠鎏金流体：CPU 逐像素二维流体 + 内置 7 色渐变）。列表顺序与 `theme::MATERIALS` 一致；`settings::fill()` 填充 `material-index` 与 `Theme.gilded`，`setting-changed("hud.material", i)` 写回配置，`main.rs` 启动和 `on_changed` 同步 HUD 的 `Theme.gilded`；`gilded` 时设置窗口隐藏渐变方案/噪音风格列表，显示内置鎏金渐变预览条；`gradient` 时显示所选方案的实时渐变预览条（`Theme.paper-color-cycle`，按场景相位采样并随 `flow-time` 流动）。旧配置 `noise_style = "gilded"` 由 `config.rs::migrate_gilded_noise` 迁移为 `material = "gilded"`、`noise_style = "liquid"`。
  - 流动渐变材质下的「噪音风格」列表（`hud.noise_style`，默认 `liquid`，仅 `material = "gradient"` 生效）：`none` / `liquid`（液体流动）/ `aurora`（极光光幕）/ `grain`（细颗粒）/ `marble`（大理石流纹）/ `wind`（草浪风：方向性阵风波 + 湍流相位扰动）；列表顺序与 `theme::NOISE_STYLES` 一致，`main.rs` 启动和 `on_changed` 里按索引写入 HUD 的 `Theme.noise-style`（0..5）。样式 1 / 2 / 4 / 5 使用 13-stop 渐变，每个 stop 调 `Theme.warped-paper-color*`（`ui/theme.slint`：Liquid = 2 层 value-noise 低频相位位移；Aurora = 平滑正弦相位位移 + 白色光幕；Marble = 嵌套 fbm 相位扭曲；Wind = 方向性行波（沿 u/v 推进）+ 2 层 fbm 湍流相位扰动 + 波峰白色高光；噪声插值为 quintic，时间漂移周期 45 s / 60 s，都能整除 2340 s 回绕）；`none` 与 `grain` 用原来的 3-stop 渐变。`grain` 额外把 `src/grain.rs` 生成的一枚 96×96 黑白颗粒贴图（`MainWindow.grain-image` → `HoverButton`，`horizontal-tiling` / `vertical-tiling: repeat`，不透明度 0.09）平铺在每行上。
  - `gilded` **不使用 Slint 渐变**（纯 1D 渐变只能做出“光柱”，已移除该近似）：`hud::flow::start_fluid_timer` 按 `hud.fluid_fps`（默认 10、1–30；与渐变的 `hud.flow_fps` 分开，`flow_speed` 仍共用）触发，按 `flow_speed` 累积相位，调用 `fluid::gilded_frame` 生成整窗 RGBA 图（约 1 texel / 逻辑像素；尺寸随窗口与 `pixel_scale` 变化）。`src/fluid.rs` 是参考 shader 的 CPU 简化版：旋转八度（36.87°）fbm4 两级嵌套域扭曲 → 6 层细节场，青玉→奶白→金调色板，`fract(...)` 等值线金脉、金箔噪声与轻微高度明暗；每行的平坦圆角矩形轮廓（`hud::glow::backdrop_alpha_at`，沿 `GLOW_MARGIN` 外衰减）取并集作为 alpha，因此整片流体是连续的，不会被逐行光晕切成横向亮带。图写回 `MainWindow.fluid-image`；`main.slint` 在 `Theme.gilded` 时用整窗 `Image` 替换背板（`board` 隐藏），`button.slint` 在 `Theme.gilded` 时不使用原来的 13-stop 逐行 `glow`，文字改用 `Theme.gilded-color` 的 7-stop 循环渐变（浅青玉→薄荷白→香槟金→暖金→奶白→浅青玉→浅金；`ramp7`，相位 `flow-time/18 + (u0+v0)*0.22`，随流动时间自动循环，每行相位不同）加深青阴影；设置窗口的 accent / accent-brush / bar-brush 和 Hub 预览条也使用 `Theme.gilded-color` 并随 `flow-time` 动画；每行另有一枚简单的行内 `glow` 高光（静止时 opacity 0，hover 时 180ms 淡入至 0.36），随按钮的 `grow` / `spread-offset` 动画移动，所以 Gilded 下 hover 有可见光晕反馈。该纹理在 hover 动画期间不重新生成（仍是静止布局的轮廓），也没有 shader 的逐像素法线/浮雕高光、星点和 ACES 色调映射。
  - 旧配置里的布尔 `gradient_noise` 由 `config.rs::migrate_legacy_noise` 迁移（false → none，true → liquid）。设置窗口自己的 accent 不是 `warped-*`，不受影响。换配色/换风格会重算渐变，无需重启。
## 构建与测试

```powershell
cargo run                 # debug：带控制台、可被 GDI 截图（HUD 不设防截图）
cargo build --release     # 无控制台；make_overlay 会设 WDA_EXCLUDEFROMCAPTURE
cargo test                # 37 个单元测试（纯逻辑，不启动 UI）
cargo fmt -- --check
```

- `build.rs`：`embed_resource` 编译 `assets/ahahub.exe.manifest.rc`（图标、清单、版本信息）+ `slint_build::compile("ui/main.slint")`（settings/theme/button 都从 main.slint 导入，一起编译）。 Slint 代码生成按文件 mtime 决定是否重跑：用备份恢复 `.slint`（mtime 变旧）或用不会改 mtime 的工具改文件时，cargo 可能不重新生成，跑的还是旧生成代码——`Get-ChildItem ui -Filter *.slint | % { $_.LastWriteTime = Get-Date }` 后重编（或 `cargo clean -p ahahub`）即可。
- release 配置：`lto = "fat"`、`codegen-units = 1`、`opt-level = "z"`、`panic = "abort"`、`strip = true`。
- `SLINT_STYLE=fluent-light`（或 `fluent-dark`）在编译时切换 Slint 基础控件风格，用来在没有系统主题的环境里验证浅色/深色；改完记得用默认环境重新编译。
- 测试范围与边界：
- **单元测试**（`cargo test`）：配置 sanitize（NaN/越界/透明度顺序/语言回退）、`alpha_from_percent`、i18n 表与回退、光晕遮罩尺寸与 scale clamp、`ButtonId` code 往返、宽度排序、窗口区域矩形（含 DPI 缩放、hover 动画余量与 hover 过渡区域）、鎏金流体的纹理尺寸/颜色范围、背景材质 id 往返与 gilded 旧配置迁移、`fluid_fps` 独立范围与间隔、overlay 窗口样式守卫。改这些纯逻辑后跑一遍。
  - **实机/脚本冒烟**（单元测试覆盖不到 Win32 行为）：启动位置（第一帧就在右边缘）、HUD 点击各动作、Transparent 循环 204→128→不透明、Overlay 进入后 `WM_CLOSE` HUD 能还原目标窗口、Top 置顶/取消 + 边框 bands 出现/消失、设置窗口打开/关闭/语言切换、DPI 切换后遮罩重建（启动时可用 `SLINT_SCALE_FACTOR` 看不同缩放下的遮罩；运行中改 Windows 显示缩放应看到 `redock` 定时器重建遮罩）、HUD 空白区点击穿透（点空白处由下层其它进程窗口收到、点按钮照常、语言切换后区域跟着行宽变化；hover 时区域跟随行位移/增长，顶部光晕不被切）。
  - 已知注意：release 版通常会经 UIAccess 重启（进程已带 UIAccess 时不重启），且 HUD 设了防截图 → 自动截图请用 debug 版；调试输出在 debug 控制台里。

## 扩展指南

- **加一个 HUD 按钮**：`hud/buttons.rs` 加枚举变体 + `label_key/badge_key`（或 `#[strum]` 属性）+ `run()` 映射 Action → `hud/actions.rs` 加处理分支 → `locales/en.yml`、`zh-CN.yml` 加文案 → `README.md`/`README-zh.md` 的按钮表里补一行。
- **加一个设置项**：`settings/config.rs` 的结构体字段 + `Default` + `sanitized()` 范围 + `set()` 的键路由 → `settings.slint` 加控件与回调 → `settings/mod.rs::fill()` 填值/文案 → `locales/*.yml` 标签 → README 配置表。
- **加一种语言**：`locales/<locale>.yml` + `i18n::LANGUAGES` 注册（设置窗口自动列出）。
- **加一个渐变配色方案**：`ui/theme.slint` 的 `ThemeScheme` 加变体 + `paper-color` 分支 → `src/theme.rs` 的 `ALL`/`id`/`name_key`/`index`（都是穷尽 match，漏了会编译报错）→ `locales/en.yml`、`locales/zh-CN.yml` 的 `theme.scheme.<id>` 显示名 → README 的配置说明。
- **实现占位功能**（Keycast / Focus / Hide）：主要改 `hud/buttons.rs::run()` + `hud/actions.rs` + 对应模块（keycast 是一个与 HUD 同风格的 overlay 窗口，但不贴右边缘，见 `keycast/mod.rs` 注释）。
- **改 HUD 尺寸/布局常量时同步的地方**：`ui/main.slint` 的 `button-height`/`glow-room`/`top-pad` 等 ↔ `hud/glow.rs` 的 `BUTTON_HEIGHT`/`GLOW_MARGIN`（遮罩必须和按钮对齐）↔ `ui/button.slint` 的 `glow-margin`；`hud/glow.rs` 的圆角/内坡常量只影响观感。
- **改窗口动作**：在 `window/mod.rs` 的 `*_of_focused_window` 入口统一处理焦点归还与 `keep_on_top`；需要新建/还原状态时，按第 4 节"只撤销自己改的"来写。

## 已知边界与限制

- HUD 固定停靠**主屏**右边缘（`hud::ensure_docked` 用 `GetSystemMetrics(SM_CXSCREEN/SM_CYSCREEN)`）；多显示器时不会跟随鼠标所在屏。
- 同时只允许一个 Overlay 窗口；Overlay 窗口在被别的进程关闭/复用句柄后不会被"追认"（身份校验会直接放弃还原）。
- 三个按钮是占位：Window · Focus、Keycast、Hide（只打日志）；`src/keycast/` 目前只有设计注释。
- 外部手改 `config.toml` 不热重载；设置窗口的 `set()` 也只在窗口内生效。
- 设置窗口重置/切换语言会重建 HUD 行并短暂重新测量（约 80 ms）；HUD 宽度以实测最宽行为准。
- 窗口关联的边框、Overlay、透明度状态都只作用于当前会话内的前台窗口；进程被强杀（任务管理器结束进程）时无法还原其他窗口的状态（正常退出和 HUD 被 `WM_CLOSE` 都有兜底）。

---

_本文档随代码演进；如果你改了模块边界、数据流或注意事项，请在这里同步。_
