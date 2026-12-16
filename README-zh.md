# ahahub

[English](README.md) | **中文**

一个 视觉效果 Windows HUD，实现窗口管理等功能

![界面效果](screenshots/overlay-glow-idle.png)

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
| Window | Maximize | 最大化焦点窗口；已最大化时缩到原尺寸的 80% 并居中；铺满全屏的窗口不做处理 |
| Window | Transparent | 循环切换窗口不透明度：100% → 80% → 50% → 100% |
| Window | Overlay | 把焦点窗口切到 overlay 模式：鼠标穿透、80% 不透明、置顶且不加边框。同时只能有一个窗口；再点一次该行即恢复 overlay 窗口，焦点在哪个窗口都无所谓 |
| Terminal | — | 用 Windows Terminal 打开 PowerShell（没有 Windows Terminal 时退回 `powershell.exe`） |
| Alacritty | — | 用默认配置打开 Alacritty |
| Explorer | — | 打开文件资源管理器 |
| Gradient | — | 切换渐变配色 |
| Keycast | — | *占位 —— 屏幕按键显示* |
| Hide | — | *占位* |
| Settings | — | *占位* |
| Exit | — | 退出程序 |

占位按钮只会打一条 `[action]` 日志，不做其它事情。

## 目录结构

```
src/
├─ main.rs              组装：建 UI、起定时器、分发点击
├─ slint_window.rs      Slint 窗口 → HWND
├─ launcher.rs          打开外部程序（Alacritty / 终端 / 资源管理器）
├─ app/                 进程启动
│  ├─ mod.rs            单实例 + UIAccess 的启动顺序
│  ├─ single_instance.rs 全局互斥体
│  └─ uiaccess.rs       提权重启，拿到"超级置顶"
├─ hud/                 HUD 窗口
│  ├─ mod.rs            右侧停靠
│  ├─ buttons.rs        按钮目录与动作分发
│  ├─ glow.rs           每行的光晕遮罩
│  └─ rows.rs           按钮定义 → 行数据
├─ keycast/             屏键窗口（占位）
├─ settings/            设置窗口（占位）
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
   ├─ overlay.rs        我们自己的窗口：样式、保持置顶
   ├─ overlay_mode.rs   overlay 窗口：穿透、80% 透明、置顶（单窗口）
   ├─ target.rs         谁持有焦点
   ├─ size.rs           Normal / Maximized / Fullscreen 分类
   ├─ topmost.rs        置顶状态
   └─ transparent.rs    不透明度循环

ui/                     Slint 界面源码
├─ main.slint           窗口布局、定时器、宽度测量
├─ button.slint         单行：光晕、文字、徽章、悬停
└─ theme.slint          OKLCH 渐变引擎与五套配色
```

## 说明

- 窗口动作永远作用在**点击那一刻持有焦点的窗口**上。HUD 从不夺取焦点，所以点完一行之后桌面状态（包括焦点）保持原样。
- "全屏"是靠几何尺寸判断的（可见边框等于显示器矩形，用 `DwmGetWindowAttribute` 取），因为无边框全屏窗口并没有被标记为"最大化"。
- 配色在 Slint 内部用 OKLCH 计算，避免渐变中途经过灰色。
- 置顶窗口的边框在独立线程里运行，由四条细长的分层、鼠标穿透的带窗口（上、下、左、右）组成，紧贴在窗口下方。窗口移动时通过 `EVENT_OBJECT_LOCATIONCHANGE` 立刻跟随，颜色以 30 Hz 刷新；配色是固定亮度的 OKLCH 色轮。窗口最小化、关闭或失去置顶状态时，边框自动消失。
- 边框用 Direct2D 画进 32 位 DIB，再通过 `UpdateLayeredWindow` 上传以获得真正的逐像素 alpha；拆成四条带是为了让 DWM 每帧只合成那圈细边，而不是整个窗口面积。
- Transparent 和 Overlay 会给没有 `WS_EX_LAYERED` 的窗口补上该样式，最后一个需要它的效果结束时再移除。鼠标穿透是 `WS_EX_LAYERED | WS_EX_TRANSPARENT` 这对样式；HUD 自己记着 overlay 窗口，所以即使点击已经到不了它，也能把它恢复。overlay 模式限制只有一个窗口：只要已有窗口处于 overlay，再点一次就恢复那个窗口（穿透、不透明度、置顶都回到进入前的状态），与焦点在哪个窗口无关，因此 HUD 永远不会造出两个穿透窗口。overlay 窗口会置顶但不加边框；对 overlay 窗口点 Top 行会被拒绝，需先退出 overlay。退出 HUD 时会退出 overlay 模式并恢复窗口。

## 许可证

MIT — see [LICENSE](LICENSE). UI built with [Slint](https://slint.dev) under the Slint Royalty-free License.

[![Made with Slint](https://raw.githubusercontent.com/slint-ui/slint/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev)
