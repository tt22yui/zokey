# AGENTS.md · 佐键 ZoKey

给在这个仓库里干活的人和 AI 工具看的约定。**与本文件冲突的一律以本文件为准**
（个人机器上的全局技能只是同一套规则的入口）。

## 项目

- Tauri 2 + React 19 + Vite。前端在 `src/`，Rust 侧在 `src-tauri/`。
- 窗口固定 **880×620、不可缩放**、自绘标题栏（`decorations:false` + 透明窗口）。
  改布局时按这个尺寸验收，别按全屏宽度估。
- dev 端口 **1430**（刻意避开脚手架默认的 1420，两个 Tauri 项目同时开会撞）。
  改端口要同步三处：`vite.config.ts` 的 `server.port`、`tauri.conf.json` 的 `build.devUrl`、
  以及 CSP 里的 `connect-src ws://localhost:1430`（HMR 的 websocket，漏了页面能开但改代码不生效）。
- 界面上品牌名用中文「佐键」；英文 `ZoKey` 只留给 exe 文件名、绿色包名、注册表键、数据目录。
- 提交信息沿用 conventional commits：`type(scope): 中文标题`，正文说清**为什么**改，
  关键数值（对比度、像素、文件大小）写进正文。

## 右键菜单的两条实现路径

文件和文件夹的菜单有**两套**实现，靠 DLL 在不在自动选：

- `src-tauri/shell-ext/`（`zokey_shell_ext.dll`，workspace 成员）：进程内 shell 扩展，
  `IShellExtInit::Initialize` 一次拿到整批 `IDataObject`，**没有 15 / 100 项上限、
  也不逐项启动**。它只做三件事：读 `menu.json`、画子菜单、把路径写成临时清单后
  拉起 `zokey.exe --verb <动作> --batch <清单>`。**业务逻辑一律不要往这里放** ——
  它跑在 explorer 进程里，崩了就是资源管理器崩了。
- 注册表静态动词（`menu.rs`）：DLL 缺失时兜底；背景 / 桌面菜单始终走这条
  （不是"选中项"，不存在多选上限）。
- CLSID 写死两处，改动必须同步：`menu.rs` 的 `SHELL_EXT_CLSID` 与
  `shell-ext/src/lib.rs` 的 `CLSID`。DLL 更新后要重启资源管理器才生效。

`single`（是否"仅单选"：选中多项时这一项不出现）现在是**用户配置项**，由进程内扩展那条路认它：
`Item.single` / `ConfigItem.single` 都是 `Option<bool>`，`None` 表示配置里没这个字段（老配置），
按动作取默认值 —— 只有 `open-terminal` 默认 `true`（即默认关掉多选），其余默认 `false`。
两侧的默认值函数（`menu.rs::default_single` / `shell-ext::default_single`）必须保持一致，
而且**只许填 `None`**：用户明确选过的 `Some(true/false)` 谁都不许覆盖，否则界面上那个开关等于白做。
注册表静态动词那条路做不了这件事 —— Windows 没给静态动词"按选中数量隐藏"的能力，所以
DLL 缺失退回静态动词、以及背景 / 桌面菜单上，「仅单选」不生效，多选时那些项照样出现（既有局限，不是开关失灵）。

## 发布

把「当前 HEAD 已经是要发的东西」变成「新版本号 + 一次提交 + 一个 annotated tag」。

只做这三件事；**不构建、不打包、不投递、不推送。**
`npm run pack` 属于流水线的下一段，与定版分开。

**出包**：`npm run pack`（= `node scripts/tauri.mjs build`）先编右键菜单 DLL、再 `tauri build`、
最后 `scripts/pack.mjs` 出四样东西：`ZoKey-v<版本>-win64.zip`（解压即用，同名文件夹里含
`zokey.exe` + `zokey_shell_ext.dll`）、`…-win64.exe` 与 `…-win64.dll`（在线更新的两个载荷）、
`latest.json`（更新清单）。不出安装包。

在线更新的仓库地址写在两处，**改仓库要一起改**：`src-tauri/src/update.rs` 的 `UPDATE_REPO`
（客户端去哪取清单）与 `scripts/pack.mjs` 的 `UPDATE_REPO`（清单里的下载链接按谁拼）。

构建由 CI 接手：打 tag 并推送后，`.github/workflows/release.yml` 在 `windows-latest` 上跑
`npm run pack` 并把 ZIP 挂到 Release。**CI 不跑测试** —— 类型检查（`npx tsc --noEmit`）与
后端单测（`cargo test --workspace`）是提交前的本地门槛，CI 里再跑一遍只是重复消耗 runner，
拦不住「本地没跑就推 tag」的情况。本地发布永远止于 tag。

### 硬规则（四条，不得自行放宽）

1. **版本号默认 patch +1**（`0.1.2 → 0.1.3`）。用户明确说了 minor / major / 具体版本才改口径；
   只说「发布」就是 patch。
2. **一定打 tag**：annotated，名字 `vX.Y.Z`，message 用「`vX.Y.Z` · 一句话标题」。
   tag 必须指向本次版本提交。
3. **默认只提交，不推送。** 用户没说「推送 / push / 推到远端 / 发到 GitHub」就到此为止，
   把推送命令写进报告让用户自己按。说了才推，且**分支和 tag 都要推**。
4. **暂存区有未提交的东西就停下来提醒**，列明细让用户选（一起发 / 先单独提交 / 先撤掉 / 取消发布）。
   绝不因为「反正要发版」就把工作区其它改动扫进版本提交。

### 版本号分布（7 处，必须一致）

| 文件 | 位置 | 谁来改 |
|---|---|---|
| `package.json` | 顶层 `version` | `npm version` |
| `package-lock.json` | 顶层 + `packages[""]` 两处 | `npm version` |
| `src-tauri/tauri.conf.json` | 顶层 `version` | 脚本 |
| `src-tauri/Cargo.toml` | `[package]` 段 `version` | 脚本 |
| `src-tauri/shell-ext/Cargo.toml` | `[package]` 段 `version` | 脚本 |
| `src-tauri/Cargo.lock` | `name = "zokey"` 那一段 `version` | 脚本 |
| `src-tauri/Cargo.lock` | `name = "zokey-shell-ext"` 那一段 `version` | 脚本 |

前两个交给 npm 才不会写坏锁文件；其余用 `scripts/bump-version.mjs` 一次改完。

```bash
node scripts/bump-version.mjs --check        # 只读：打印各处版本，不一致时退出码 1
node scripts/bump-version.mjs                # patch（默认）
node scripts/bump-version.mjs minor
node scripts/bump-version.mjs 0.2.5          # 指定版本
```

### 流程

#### 0 · 预检（任何一步不通过就别往下走）

```bash
git status --porcelain                        # XY：X=已暂存、Y=工作区改动、??=未跟踪
git diff --cached --name-only                 # 硬规则 4 的判据
git tag --list "v*" --sort=-v:refname | head -5
node scripts/bump-version.mjs --check
```

- **暂存区非空** → 按硬规则 4 停下提问，不要自己决定。
- 工作区有改动 / 未跟踪文件 → 不阻断，但报告里点明一句（否则用户以为它们进了 tag）；
  **绝不** `git add -A` 或 `git add .`。
- 各处版本号不一致 → 停下，列出各文件版本让用户定基准，别猜。

#### 1 · 升版本号

```bash
node scripts/bump-version.mjs                 # 或 minor / 0.2.5
git diff --stat                               # 确认只有版本文件变了
```

> 实测：`npm version` 只拦**暂存区**，工作区里没暂存的改动它照改不误。
> 所以硬规则 4 得靠预检时的 `git status --porcelain` 自己守，指望不上它。

#### 2 · 提交（只提交版本文件）

```bash
git add package.json package-lock.json src-tauri/tauri.conf.json src-tauri/Cargo.toml \
  src-tauri/shell-ext/Cargo.toml src-tauri/Cargo.lock
git commit -m "chore(release): v0.1.3"
```

不 `--amend`、不 `--no-verify`。若用户选了「一起发」，才把这些改动一并放进这次提交，
并在报告里说明放了什么。

#### 3 · 写 CHANGELOG（打 tag 前必须做）

仓库根目录的 `CHANGELOG.md` 是 Release 正文的唯一来源：

```bash
git log --oneline v0.1.2..HEAD                # 换成上一个 tag，照着写
```

在文件里加一节，标题写成 `## vX.Y.Z — 一句话标题`（**版本号带 v，和 tag 完全一致**），
紧接一行日期 `YYYY-MM-DD`，把 `[Unreleased]` 里的内容挪进来：

```markdown
## v0.1.3 — 三视图统一成行式列表

2026-12-03

- …
```

正文由 `scripts/release-notes.mjs` 从这一段抽出来（`--tag` 认 `vX.Y.Z`；旧写法
`## [vX.Y.Z] - 日期` 也认，历史段不用改写）。发版前可以先本地看一眼会长什么样：

```bash
node scripts/release-notes.mjs --tag v0.1.3 --stdout
```

漏写这段不会让流水线失败，但 Release 正文会变成一句「本版未在 CHANGELOG.md 里记条目」，
等于发了个没有发布日志的版本 —— 发版前自己核对一眼。

#### 4 · 打 tag

先提炼一句话标题：

```bash
git log --oneline v0.1.2..HEAD                # 换成上一个 tag
```

```bash
git tag -a v0.1.3 -m "v0.1.3 · 三视图统一成行式列表"
git tag --points-at HEAD                      # 自检：tag 确实在 HEAD 上
```

同名 tag 已存在 → 停，让用户决定换版本号还是先撤旧 tag。**不覆盖、不加 `-f`。**

#### 5 · 报告

按这个顺序给结论，简短：

- 版本号：`0.1.2 → 0.1.3`，改了哪几个文件
- 提交：`fd269c2 chore(release): v0.1.3`
- tag：`v0.1.3`（annotated，指向 `fd269c2`）
- 未推送状态 + 下一步命令（**只写不执行**）：

```bash
git push origin main
git push origin v0.1.3
```

### 失败处理

| 现场 | 做法 |
|---|---|
| 脚本报版本号不一致 | 停下，列出各文件版本，让用户定基准 |
| 提交后版本号写错、tag 还没打 | 改文件 → `git commit --amend`（**仅限未打 tag 且未推送**） |
| tag 打在了错的 commit | `git tag -d v0.1.3` 重打，先确认没推送过 |
| CI 发的 Release 正文写着「本版未记条目」 | CHANGELOG 漏了版本段：补上后删 tag 重打（tag 未推送时），或直接重跑工作流 |
| 用户要「发布并推送」但推送被拒 | 报原文，不 `--force`、不擅自 rebase |
| 构建产物没更新就发版 | 提醒：发布不含构建，ZIP 需要另行 `npm run pack` |
