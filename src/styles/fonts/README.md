# 字体

两款都是 **SIL Open Font License 1.1**，允许随软件嵌入与再分发，许可正文就是同目录的
`Inter-OFL.txt` / `Atkinson-Hyperlegible-Mono-OFL.txt`（OFL 要求随字体一起分发许可，别删）。

| 文件 | 字体 | 来源 | 上游 |
|---|---|---|---|
| `inter-400.woff2` | Inter | `@fontsource/inter@5.3.0` 的 `files/inter-latin-400-normal.woff2` | https://github.com/rsms/inter |
| `atkinson-hyperlegible-mono-400.woff2` | Atkinson Hyperlegible Mono | `@fontsource/atkinson-hyperlegible-mono@5.3.0` 的 `files/atkinson-hyperlegible-mono-latin-400-normal.woff2` | https://github.com/googlefonts/atkinson-hyperlegible-next-mono |

两个文件都是 **latin 子集**：只覆盖拉丁字母与常用标点，中文交给 `--font-display` 里的
系统字体回退（Microsoft YaHei UI / PingFang SC）。这样 woff2 只有 10–24 KB，界面不依赖网络。

## 为什么不用 Host Grotesk

初版用的是 Fontshare 的 Host Grotesk。它由 ITF 以 *ITF Free Font License* 发布，
那份许可给的是**使用**权，不是再分发权 —— 把 woff2 提交进公开仓库等于把字体文件本身发给所有人。
开源前换成了 OFL 的 Inter，观感接近（中性无衬线），授权链干净。

## 换字体时要同步的地方

1. `src/styles/app.css` 的 `@font-face`（`font-family` 与 `src` 两行）；
2. `src/styles/app.css` 的 `--font-display`（带中文回退那一版）；
3. `src/styles/tokens.css` 的 `--font-display`；
4. 新字体的许可正文放进本目录。
