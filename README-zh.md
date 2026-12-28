# AhaHub

[English](README.md) | **中文**

一个 视觉效果 Windows HUD，实现窗口管理等功能

![界面效果](screenshots/ahahub.png)

## 环境要求

- Windows 10 或 11
- Rust 1.85+（项目使用 edition 2024）
- 如果想让 HUD 压住全屏游戏，需要**以管理员身份**运行：启动时程序会尝试带着 UIAccess 令牌重新启动自己。拿不到令牌也能用，只是全屏应用可能把 HUD 盖住。

## 构建与运行

```powershell
cargo run              # 调试版：带控制台日志，窗口可以被截图
cargo build --release  # 优化版
```

调试版故意保持"可截屏"，方便边改 UI 边看效果；发布版才会把自己从录屏里隐藏。

## 按钮

屏幕上的顺序按实测宽度排列，所以下表不是视觉顺序。

| 行 | 徽章 | 作用 |
| --- | --- | --- |
| Window | Top | 对焦点窗口切换置顶；置顶后窗口周围会有一圈渐变边框 |
| Window | Focus | *占位* |
| Window | Maximize | 最大化焦点窗口；已最大化时缩到原尺寸的 80%（可在设置里改）并居中；铺满全屏的窗口不做处理 |
| Window | Transparent | 循环切换窗口不透明度：100% → 80% → 50% → 100%（两档百分比可在设置里改） |
| Window | Overlay | 把焦点窗口切到 overlay 模式：鼠标穿透、80% 不透明（可调）、置顶且不加边框。同时只能有一个窗口；再点一次该行即恢复 overlay 窗口，焦点在哪个窗口都无所谓 |
| Terminal | — | 打开设置里选择的默认终端：自动模式优先 Windows Terminal，其次已安装的第三方终端（Alacritty、Rio、Warp、Hyper、WezTerm、Tabby、Terminus、ConEmu、Cmder、MobaXterm、Git Bash），最后经典系统控制台跑 PowerShell（再退回 `cmd.exe`）；可在 设置 → 终端 里更改 |
| Explorer | — | 打开文件资源管理器 |
| TaskMgr | — | 打开任务管理器 |
| Remote Desktop Client | — | 打开远程桌面连接；默认直接连到上次保存的计算机（`mstsc /v:<主机>`），自动连接可在设置里关闭。窗口已打开时再点一次会把该窗口提到前台，不会重复开连接 |
| Keycast | — | *占位 —— 屏幕按键显示* |
| Hide | — | *占位* |
| Settings | — | 打开设置窗口，实时修改边框、窗口动作与 HUD 的参数；窗口底部有“关于”（名称、版本、协议） |
| Exit | — | 退出程序 |

占位按钮只会打一条 `[action]` 日志，不做其它事情。

HUD 窗口的形状被裁成“按钮行 + 光晕余量”：窗口里的空白区域（上下留白、窄行左侧
空白等）鼠标直接穿透到下层窗口，只有按钮和它的光晕接收点击。

## 目录结构

```
src/
├─ main.rs              组装：建 UI、接回调、分发点击
├─ slint_window.rs      Slint 窗口 → HWND
├─ launcher/            打开外部程序（终端 / 资源管理器 / 任务管理器 / 远程桌面）
├─ i18n.rs              语言列表、rust-i18n 封装（默认英语）
├─ app/                 进程启动
│  ├─ mod.rs            单实例 + UIAccess 的启动顺序
│  ├─ single_instance.rs 全局互斥体
│  └─ uiaccess.rs       提权重启，拿到"超级置顶"
├─ hud/                 HUD 窗口
│  ├─ mod.rs            右侧停靠
│  ├─ actions.rs        点击按钮后执行的动作（窗口操作、启动器）
│  ├─ buttons.rs        按钮目录与动作映射
│  ├─ flow.rs           动画时钟与渐变/流体定时器
│  ├─ glow.rs           每行的光晕遮罩
│  ├─ region.rs         窗口区域：只有按钮 + 光晕余量接收鼠标（空白处穿透）
│  ├─ wiring.rs         Slint 布局 → 宽度排序、光晕遮罩与窗口区域
│  └─ rows.rs           按钮定义 → 行数据
├─ keycast/             屏键窗口（占位）
├─ settings/            设置窗口
│  ├─ mod.rs            设置窗口的创建、填充与回调
│  └─ config.rs         配置（TOML）的读写、默认值、范围限制与全局访问
└─ window/              所有与 Windows 窗口打交道的代码
   ├─ mod.rs            对焦点窗口的操作编排：执行 + 收尾
   ├─ border/           置顶窗口的渐变边框
   │  ├─ mod.rs         线程、四条带窗口、跟踪、Z 序
   │  ├─ window.rs      分层/穿透的带窗口与窗口区域
   │  ├─ render.rs      Direct2D 把环画进 DIB（逐像素 alpha）
   │  └─ colors.rs      OKLCH 色轮
   ├─ click_through.rs  鼠标穿透样式（WS_EX_LAYERED | WS_EX_TRANSPARENT）
   ├─ focus.rs          焦点读取 / 归还
   ├─ layered.rs        Transparent 与 Overlay 共用的 WS_EX_LAYERED 记账
   ├─ maximize.rs       最大化 / 缩到 80% 并居中
   ├─ overlay_window.rs 我们自己的窗口：样式、保持置顶
   ├─ overlay_mode.rs   overlay 窗口：穿透、80% 透明、置顶（单窗口）
   ├─ target.rs         谁持有焦点
   ├─ size.rs           Normal / Maximized / Fullscreen 分类
   ├─ topmost.rs        置顶状态
   └─ transparent.rs    不透明度循环

ui/                     Slint 界面源码
├─ main.slint           窗口布局、定时器、宽度测量
├─ button.slint         单行：光晕、文字、徽章、悬停
├─ settings.slint       设置窗口：左侧导航、按按钮分页的 SpinBox 与“关于”
└─ theme.slint          OKLCH 渐变引擎与五套配色

locales/                rust-i18n 翻译表
├─ en.yml               英语（源语言，回退）
└─ zh-CN.yml            简体中文

assets/                 打包资源
├─ logo.ico             程序 / 窗口图标
└─ logo.png             界面中使用的 256px 图标（由 logo.ico 提取）
```

> 详细架构、启动/点击数据流、设计决策与注意事项见 [ARCHITECTURE.md](ARCHITECTURE.md)。

## 设置

点 HUD 的 **Settings** 行打开设置窗口。窗口左侧是导航，每一页对应一个按钮或一组功能：

| 页面 | 内容 |
| --- | --- |
| Window · Top | 置顶窗口边框：厚度、圆角、色轮转速、OKLCH 亮度/彩度、重绘间隔 |
| Window · Maximize | 已最大化窗口再按 Maximize 时缩到的百分比 |
| Window · Transparent | Transparent 的两档不透明度 |
| Window · Overlay | overlay 窗口的不透明度 |
| 远程桌面 | 是否自动连接上次保存的计算机（关闭后只打开连接窗口） |
| 终端 | Terminal 按钮默认启动哪个终端：自动（优先 Windows Terminal）、本机已安装的终端、或系统控制台 |
| Language | 界面语言（English / 简体中文），立即生效 |
| Hub | 分三个子分区：主题（背景材质、渐变方案/噪音风格、实时渐变预览条）、流动（渐变/流体帧率、速度）、布局（HUD 距右边缘距离） |
| About | 软件名、描述、版本、MIT 协议、作者，以及仓库（AhaHub）和 Slint 的链接 |

所有改动立即生效并写入 `%APPDATA%\ahahub\config.toml`；文件里的缺省键会回落到默认值，手改后重启也能生效（越界值会被夹回允许范围）。

| 分组 | 键 | 默认 | 说明 |
| --- | --- | --- | --- |
| （根） | `language` | `en` | 界面语言：`en`、`zh-CN` |
| border | `thickness` | 4.0 | 边框可视厚度（逻辑像素，按目标 DPI 缩放） |
| border | `radius` | 10.0 | 边框外圆角半径（逻辑像素） |
| border | `hue_speed` | 90.0 | 色轮转速（度/秒） |
| border | `lightness` | 0.82 | OKLCH 亮度（0.50–0.95） |
| border | `chroma` | 0.19 | OKLCH 彩度（0–0.30） |
| border | `frame_ms` | 33 | 边框重绘间隔（毫秒，8–200） |
| window | `maximize_shrink` | 80 | 已最大化窗口再点 Maximize 时缩到的百分比 |
| window | `transparency_high` | 80 | Transparent 第一档不透明度（%） |
| window | `transparency_low` | 50 | Transparent 第二档不透明度（%） |
| window | `overlay_opacity` | 80 | overlay 窗口的不透明度（%） |
| hud | `flow_fps` | 30 | 渐变流动的帧率（1–120） |
| hud | `fluid_fps` | 10 | 翡翠鎏金流体纹理的帧率（1–30），独立于 `flow_fps` |
| hud | `flow_speed` | 1.0 | 渐变流动速度倍率（0.1–5.0） |
| hud | `screen_margin` | 16 | HUD 距屏幕右边缘的距离（逻辑像素，按 HUD 窗口 DPI 缩放） |
| hud | `scheme` | `aurora` | 渐变配色方案 id：`aurora`、`candy`、`rosy-celestial`、`prism`、`pulse`（在设置的 Hub 页选择；旧的数字值在读取时会自动迁移） |
| hud | `material` | `gradient` | 背景材质：`gradient`（流动 Slint 渐变，使用所选配色方案 + 噪音风格）或 `gilded`（CPU 逐像素生成的翡翠鎏金二维流体，帧率独立可配（`fluid_fps`，默认 10），自带内置 7 色渐变）；旧配置的 `noise_style = "gilded"` 读取时迁移为 `material = "gilded"` |
| hud | `noise_style` | `liquid` | 流动渐变的噪音风格（`material = "gradient"` 时生效）：`none`、`liquid`（液体流动）、`aurora`（极光光幕）、`grain`（平铺细颗粒叠加）、`marble`（大理石流纹）、`wind`（草浪风：方向性阵风波 + 湍流扰动）；旧布尔键 `gradient_noise` 读取时迁移（`false` → `none`，`true` → `liquid`） |
| hud | `remote_auto_connect` | `true` | 远程桌面按钮自动连接上次保存的计算机（即 `mstsc` 最近一条记录）；`false` 时只打开连接窗口 |
| hud | `terminal` | `auto` | Terminal 按钮默认终端：`auto`、`wt`、`alacritty`、`rio`、`warp`、`hyper`、`wezterm`、`tabby`、`terminus`、`conemu`、`cmder`、`mobaxterm`、`gitbash`、`system`；`auto` 或所选终端未安装时按 Windows Terminal → 已安装第三方终端 → 系统控制台回退 |

配置只在进程里存一份（`config.rs` 里的全局 `LazyLock<RwLock<Config>>`）：读路径拿快照（边框线程每拍一次），设置窗口通过一个 `update()` 写入、校验并落盘。这样不用把配置句柄穿进边框线程、窗口动作和每个 Slint 回调，改参数也无需重启。

## 多语言

界面翻译用 [`rust-i18n`](https://github.com/longbridge/rust-i18n)：翻译表在 `locales/en.yml`（源语言兼回退）和 `locales/zh-CN.yml`，由 `src/main.rs` 里的 `rust_i18n::i18n!("locales", fallback = "en")` 在编译期嵌入，程序运行时不需要额外的翻译文件。

默认英语；在设置窗口的 **Language** 页切换后立即生效——HUD 按钮文字、设置窗口本身、关于页都会换语言，选择会写回 `config.toml` 的 `language` 键。HUD 的按钮顺序按实测宽度排，所以切语言后会重新测量、重新排序。

要加一门语言：在 `locales/` 下加 `<locale>.yml`，再在 `src/i18n.rs` 的 `LANGUAGES` 里注册（locale id 与文件名一致，显示名用该语言自己的写法）。

## 说明

- 窗口动作永远作用在**点击那一刻持有焦点的窗口**上。HUD 从不夺取焦点，所以点完一行之后桌面状态（包括焦点）保持原样。
- "全屏"是靠几何尺寸判断的（可见边框等于显示器矩形，用 `DwmGetWindowAttribute` 取），因为无边框全屏窗口并没有被标记为"最大化"。
- 配色在 Slint 内部用 OKLCH 计算，避免渐变中途经过灰色。
- 置顶窗口的边框在独立线程里运行，由四条细长的分层、鼠标穿透的带窗口（上、下、左、右）组成，紧贴在窗口下方。窗口移动时通过 `EVENT_OBJECT_LOCATIONCHANGE` 立刻跟随，颜色按设置里的重绘间隔（默认 33 ms）刷新；配色是 OKLCH 色轮（亮度、彩度、转速均可在设置里改）。窗口最小化、关闭或失去置顶状态时，边框自动消失。
- 边框用 Direct2D 画进 32 位 DIB，再通过 `UpdateLayeredWindow` 上传以获得真正的逐像素 alpha；拆成四条带是为了让 DWM 每帧只合成那圈细边，而不是整个窗口面积。
- Transparent 和 Overlay 会给没有 `WS_EX_LAYERED` 的窗口补上该样式，最后一个需要它的效果结束时再移除。鼠标穿透是 `WS_EX_LAYERED | WS_EX_TRANSPARENT` 这对样式；HUD 自己记着 overlay 窗口，所以即使点击已经到不了它，也能把它恢复。overlay 模式限制只有一个窗口：只要已有窗口处于 overlay，再点一次就恢复那个窗口（穿透、不透明度、置顶都回到进入前的状态），与焦点在哪个窗口无关，因此 HUD 永远不会造出两个穿透窗口。overlay 窗口会置顶但不加边框；对 overlay 窗口点 Top 行会被拒绝，需先退出 overlay。退出 HUD 时会退出 overlay 模式并恢复窗口。

## 许可证

MIT — see [LICENSE](LICENSE). UI built with [Slint](https://slint.dev) under the Slint Royalty-free License.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
