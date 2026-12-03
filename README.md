# 佐键 ZoKey

把 Windows 的**右键菜单**、**发送到**、**开始菜单**收进一个窗口里管。

装完不接管系统：只动当前用户的注册表、发送到目录与开始菜单快捷方式，系统自带的项一律不动，
总开关默认关着——关着的时候注册表里连一个键都不会多出来。

## 能做什么

**右键菜单**——八项内置动作，收在「佐键」子菜单下，逐项开关、拖动手柄排序、改名的同时改出现位置：

| 动作 | 默认 | 出现位置 |
| --- | --- | --- |
| 复制文件名 | 开 | 文件 |
| 复制路径 | 开 | 文件、文件夹 |
| 建副本 | 开 | 文件 |
| 打开终端 | 开 | 文件夹、背景、桌面 |
| 收进目录 | 开 | 文件、文件夹 |
| 发送到开始菜单 | 开 | 文件、文件夹 |
| 解散目录 | 关 | 文件夹 |
| 解除锁定 | 开 | 文件、文件夹 |

多选时「复制文件名 / 复制路径」按行输出，粘进表格或命令行都还能用。
每一项可以单独设置「支持多选」，默认只有「打开终端」是关的（关掉即"仅单选"：选中多项时这一项不出现）。
「打开终端」默认只在选中单项时出现：多选时它会把每个文件夹各开一个标签页，一次选中一堆就是满屏标签页。
（命令行 `zokey.exe --verb open-terminal A B` 仍然按整批处理，只是右键里默认不给这个入口；在界面上打开它的「支持多选」就能多选。）
文件和文件夹的菜单由进程内扩展（`zokey_shell_ext.dll`）提供，**选中多少项都能用**：
纯注册表动词在 15 项（Document）/ 100 项（Player）以上会被资源管理器直接隐藏。
扩展缺失时自动退回注册表动词那套，背景 / 桌面菜单始终走注册表，不受影响。
注意「仅单选」只在进程内扩展这条路上生效：注册表静态动词没法按选中数量决定显不显示，退回去时那些项在多选下照样出现。
「复制路径」可以选带不带引号：带引号时每项包成 `"C:\我的 文件\报告.docx"`，粘进终端不会被空格截断。
「建副本」在同目录留一份「名字 - 副本」，再点一次编号往后排，和资源管理器的习惯一致。
「解除锁定」删掉「来自网络」的 `Zone.Identifier` 标记，选中文件夹时按整棵子树处理。
子菜单末尾固定有一项「打开佐键」，把窗口叫回来；不想要可以在列表里关掉。

**发送到**——列出 `shell:sendto` 里的目标，能开关、能添加、能移除。关掉不是删掉，
文件被挪到 exe 旁边的 `disabled/sendto`，随时能打开。

**开始菜单**——扫描用户与全局两份「程序」目录。隐藏只是给 `.lnk` 加个 `.zokeyhidden` 后缀，
快捷方式还留在原处，改回来就恢复。

## 安装

到 [Releases](https://github.com/tt22yui/zokey/releases) 下最新一版，只有一个包：

- `ZoKey-v<版本>-win64.zip`——解压到任意**可写**目录，双击 `zokey.exe` 就能用。
  压缩包里是同名文件夹，`zokey.exe` 旁边的 `zokey_shell_ext.dll` **不能删**：
  它是进程内右键菜单扩展，缺了会退化成注册表静态动词（多选时没有「不限项数」那套能力）。
  没有安装程序、不写开机启动项；删掉文件夹就等于卸载（卸载前先在界面右上角关掉总开关，
  否则它写进 `HKCU` 的右键菜单键还会留着）。

系统要求：Windows 10 / 11 x64，带 WebView2 运行时（Win11 自带，Win10 装了新版 Edge 就有）。

> 佐键是单实例的：已经在运行时再双击，不会开出第二个窗口，只是把原来那个叫到前面。

## 更新

启动时会静默查一次 GitHub Releases 上的版本清单（查不到就什么都不发生，不弹错）。
有新版本时，右上角会出现「新版本 x.y.z」按钮：

1. 点开是更新说明和「下载并重启」；
2. 确认后下载新的 `zokey.exe` 与 `zokey_shell_ext.dll`，逐个校验 sha256；
3. 校验通过后程序自动退出、替换这两个文件、再重新打开 —— 版本号变了，**配置一项不动**。

替换器只碰程序目录里的这两个文件，`menu.json`、`icons/`、`disabled/` 都不会被覆盖。
如果 `zokey_shell_ext.dll` 正被资源管理器用着、一时换不掉，程序本身照样更新到新版，
弹窗会说明「重启资源管理器（或重新登录）后右键菜单才换成新版」。

不想自动更新的，直接下 `ZoKey-v<版本>-win64.zip` 覆盖也一样。

## 配置放在哪

配置跟着 exe 走，整个文件夹拷走就能带走设置：

| 路径（exe 同目录） | 内容 |
| --- | --- |
| `menu.json` | 右键菜单的条目、顺序、总开关 |
| `icons/` | 内置动作的图标，注册表里菜单项的 `Icon` 指向它们 |
| `disabled/sendto/` | 被关掉的「发送到」目标 |
| `verb.log` | 右键动作的执行记录，出错时先看这个。只记动作、数量与报错，**不记文件名和路径** |

更早的版本把配置放在 `%APPDATA%\ZoKey`，启动时会自动搬过来一次（目标已存在就不覆盖）。

注册表只碰这几处，都在 `HKEY_CURRENT_USER` 下：
`Software\Classes\*\shell`、`Directory\shell`、`Directory\Background\shell`、`DesktopBackground\shell`，
子菜单统一挂在 `ZoKey` 这个键名下。

## 开发

需要 Node.js 22+ 与 Rust 1.77+（Windows 上还要 MSVC 工具链与 WebView2）。

```bash
npm install
npm run dev          # 只开前端，浏览器里看，用的是 mock 示例数据
npm run tauri dev    # 真机调试
npm run build        # 类型检查 + 打包前端到 dist/
npm run tauri build  # 本地构建，编 exe 与右键菜单 DLL，但不打 zip
npm run pack         # 一条命令出绿色包 ZoKey-v<版本>-win64.zip
npm run check        # 只跑类型检查
```

几个别踩的坑（改布局前先看 `AGENTS.md`）：

- 窗口固定 **880×620、不可缩放**，验收按这个尺寸来，别按整屏宽度估。
- dev 端口是 **1430**（避开脚手架默认的 1420）。改端口要同步三处：`vite.config.ts` 的 `server.port`、
  `tauri.conf.json` 的 `devUrl`、CSP 里的 `connect-src ws://localhost:1430`。
- 界面上品牌名写中文「佐键」；英文 `ZoKey` 只用于 exe 文件名、绿色包名、注册表键与子菜单键名。

## 目录

```
src/                    前端（React 19 + Vite 7）
  components/           标题栏、工具栏、三个视图、对话框
  lib/                  Tauri 命令封装、类型、示例数据
  styles/               设计变量与全局样式
src-tauri/              Rust 侧
  src/menu.rs           右键菜单：注册表读写、排序、子菜单同步
  src/verbs.rs          右键动作执行端（带 --verb 启动，不开窗口）
  src/sendto.rs         发送到
  src/startmenu.rs      开始菜单扫描与隐藏
  src/shortcut.rs       建 / 读 .lnk
  src/icons.rs          从 exe 里抠图标
scripts/bump-version.mjs  一次改完 7 处版本号
scripts/release-notes.mjs 从 CHANGELOG 本版段生成 Release 正文
scripts/tauri.mjs  `npm run tauri` 的包装层：build 之后自动出包
scripts/pack.mjs  出 ZoKey-v<版本>-win64.zip（exe + 右键菜单 DLL）
.github/workflows/release.yml  打 v* 标签后构建、发 Release
```

## 发布

发版规则写在 [`AGENTS.md`](AGENTS.md)：升版本号 → 提交 → 写 `CHANGELOG.md` 里对应小节 → 打 `vX.Y.Z` tag。
推送 tag 后 CI 只做打包与发布（构建绿色版 ZIP，唯一的发布产物）；类型检查与后端单测是提交前的本地门槛，
CI 不再重跑。

## 许可

[AGPL-3.0-only](LICENSE)。Copyright 2026 ZoKey。

改过之后如果作为网络服务对外提供，需要按 AGPL 第 13 条向使用者提供源码；
自己用、原样分发不受影响。
