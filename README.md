# LunarDesk

Windows 11 任务栏农历日历（个人自用、非商用）。

LunarDesk 是 [dogeCalendar v0.1.9](https://github.com/l9rw/dogeCalendar)（Apache-2.0）的修改版，重点改造任务栏时钟与稳定性。

## 当前能力

- 任务栏严格使用原生时钟矩形（96 DPI 下 62×48），三行显示：
  - `09:47:55`
  - `周六12月5日`
  - `十月廿七`
- 不遮挡网络/音量/蓝牙图标；不注入 explorer、不使用全局鼠标钩子。
- 点击任务栏时钟打开 420×640 深色日历面板。
- 农历、24 节气、数九、腊八/小年、法定节假日/调休。
- 启动 5 秒后接管任务栏；前 5 秒保留原生时钟。
- 全屏/演示/静默状态自动隐藏 overlay；退出恢复原生时钟。
- 单实例；退出/重启 explorer 后可恢复。

## 状态

这是个人自用构建，不是完整商业产品：

- P0 核心可用；2 小时浸泡通过（约 0.70% 单核、16.3MB 工作集）。
- 125%/150% DPI、RDP/锁屏/睡眠尚未完整验证。
- 侧边栏、优效日历 CLI 只读、节日管理 CRUD 仍待完善。
- 任务栏字体偏小，后续计划改 DirectWrite 并增加紧凑模式。
- 没有上游自动更新；请手动更新。

## 构建

需要 Windows 11、Rust stable（MSVC）、Visual Studio Build Tools（C++ 桌面开发）、Node.js 20+。

```powershell
npm install
npm run build
npm run tauri build -- --bundles nsis
```

产物：

- `src-tauri/target/release/calendar-desktop.exe`
- `src-tauri/target/release/bundle/nsis/LunarDesk_0.1.9_x64-setup.exe`

## 许可证与归属

- 本项目基于 dogeCalendar v0.1.9，Apache License 2.0。
- 原始项目：https://github.com/l9rw/dogeCalendar
- 修改说明见 `MODIFICATIONS.md`，归属声明见 `NOTICE`。
- 本项目与 dogeCalendar 上游作者、优效日历均无隶属或背书关系。
- 优效日历仅通过其官方 CLI 只读调用；不包含其代码、图标、主题或皮肤资源。

## 已知限制

- 任务栏是 top-level overlay（视觉嵌入），不是 explorer 的 XAML 子控件。
- 62px 宽度下完整信息只能三行小字；放大字体需要紧凑模式或浮动时钟。
- 未做代码签名，首次安装可能触发 SmartScreen。
