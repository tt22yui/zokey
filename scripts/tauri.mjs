/**
 * `npm run tauri …` 的包装层：让 **`npm run tauri build` 一条命令直接出包**。
 *
 * 为什么需要包装：Tauri 的 `bundle.targets` 没有 `zip`（合法值只有 deb/rpm/appimage/nsis/msi/
 * app/dmg/all），Windows 那种「解压即用」的 zip 只能由脚本现打。而 npm 的 `post*` 钩子看不到
 * 子命令（`posttauri` 会在 `tauri dev` 之后也跑），所以只能在入口处判 `build`。
 *
 * 本仓库还多一件事：进程内右键菜单扩展 `zokey_shell_ext.dll` 是 workspace 的另一个成员，
 * `tauri build` 到底编不编它取决于 Tauri 内部的成员选择 —— 不靠它，出包前显式编一次。
 *
 * 行为：
 *   npm run tauri dev / info / icon …   → 原样透传给 CLI，不做任何后处理
 *   npm run tauri build                 → 编 DLL + 编译 + 出包（ZoKey-v<ver>-win64.zip）
 *   npm run tauri build --no-bundle     → 只编译，不出包（尊重用户原意）
 *
 * 注意：直接 `npx tauri build` 会绕过这里，只出裸可执行文件、也不带 DLL。
 */

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = join(root, "src-tauri");
const args = process.argv.slice(2);

/**
 * 本地 CLI 走 **JS 入口**（`@tauri-apps/cli` 的 `bin` 指的就是它）而不是 `.bin/tauri.cmd`：
 * 用 node 直接跑就不用经 shell —— Windows 的 shell 模式会把「命令 + 参数」拼成一行交给
 * cmd.exe 且不补引号，路径里有空格（`C:\Program Files\nodejs\node.exe`、仓库放在带空格的
 * 目录下）都会被截断。
 * 找不到本地包才退回 `npx tauri`（离线/CI 上 npx 只会用本地已装的）。
 */
const cliJs = join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
const useLocal = existsSync(cliJs);
const command = useLocal ? process.execPath : "npx";
const commandArgs = useLocal ? [cliJs, ...args] : ["tauri", ...args];

/**
 * 执行子进程。
 *
 * `shell` 必须**按需开**，不能见 Windows 就开：shell 模式下 Node 只是把「命令 + 参数」
 * 用空格拼成一行丢给 cmd.exe，**不给含空格的路径补引号** —— Node 装在
 * `C:\Program Files\nodejs\node.exe` 时 `process.execPath` 就被截成 `C:\Program`。
 *
 * 所以只有「必须经 shell」的场景才开：Windows 上的 `npx.cmd`（Node 18.20.2 起也不允许
 * 直接 spawn `.cmd`）。主路径是 `node tauri.js`，全程不经 shell。
 */
const run = (cmd, argv, { cwd = root, shell = false } = {}) =>
  spawnSync(cmd, argv, {
    cwd,
    stdio: "inherit",
    shell,
    // 传 env 时也要带上完整环境：Windows 上丢了 SystemRoot / PATH 会直接起不来
    env: { ...process.env },
  });

const sub = args[0];
const wantsBundle = sub === "build" && !args.includes("--no-bundle");

if (wantsBundle) {
  // 先编 DLL：它和 exe 是同一个 workspace，共用 target 目录，先跑还能在 tauri build
  // 那几分钟之前就把「扩展编不过」这种错误暴露出来
  console.log("");
  console.log("── 编译右键菜单扩展（进程内 DLL）───────────────────");
  const dll = run("cargo", ["build", "--release", "-p", "zokey-shell-ext"], { cwd: tauriDir });
  if (dll.status !== 0) {
    process.exit(dll.status ?? 1);
  }
}

const built = run(command, commandArgs, { shell: !useLocal && process.platform === "win32" });
if (built.status !== 0) {
  // 编译/开发服务器自己失败了：不要掩盖它的退出码，也不要再往下打包
  process.exit(built.status ?? 1);
}

if (!wantsBundle) {
  process.exit(0);
}

console.log("");
console.log("── 编译完成，开始出包 ──────────────────────────────");
const packed = run(process.execPath, [join(root, "scripts", "pack.mjs")]);
process.exit(packed.status ?? 0);
