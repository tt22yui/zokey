/**
 * 出包：把 `src-tauri/target/release` 里的两个产物打成一个 Windows 绿色包。
 *
 * 本仓库**只有一个**交付形态：
 *
 *   ZoKey-v<ver>-win64.zip    解压即用（里面是同名文件夹，含 exe 与右键菜单 DLL）
 *
 * 为什么必须两个文件一起发：`zokey_shell_ext.dll` 得和 exe **同目录**，资源管理器才按文件名
 * 加载得到进程内右键菜单。只发 exe 会静默退化成注册表静态动词 —— 没有多选上限那套能力。
 * 也正因为如此，这里不产「裸 exe」载荷，更没有 `latest.json`：那个清单服务于自动更新，
 * 本项目没有更新通道。
 *
 * 为什么 zip 由脚本现打、不用 Tauri 的 bundle：`bundle.targets` 里没有 `zip`
 * （合法值只有 deb/rpm/appimage/nsis/msi/app/dmg/all），而 `bundle.active` 是 false —— 
 * 本程序的数据跟着 exe 走，用安装器装到别处等于打开就空列表。
 *
 * 只用 Windows 自带的 bsdtar 出 zip（`tar.exe -a -c -f x.zip` 会按扩展名选格式），
 * 不引第三方压缩库。**别走 PATH 上的 `tar`** —— Git Bash 里那个是 GNU tar，
 * 不认 `-a` + `.zip`，会静默生成一个 tar 包。
 *
 * 入口：平时不用直接跑它 —— `npm run pack`（= `node scripts/tauri.mjs build`）会在编译完
 * 自动调这里。单跑 `node scripts/pack.mjs` 只做打包，要求产物已经存在。
 */

import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, unlinkSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = join(root, "src-tauri");
const releaseDir = join(tauriDir, "target", "release");

/** 版本号以 tauri.conf.json 为准：打进 exe 的资源版本就是它，文件名跟着它走。 */
const { version } = JSON.parse(readFileSync(join(tauriDir, "tauri.conf.json"), "utf8"));

/**
 * 产物基名。Windows 固定写 `win64`：本项目只发 x64（进程内 shell 扩展是 COM 组件，
 * 交叉编译到别的架构没有意义，也没有可验证的机器）。
 */
const name = `ZoKey-v${version}-win64`;

/** 要一起塞进包里的两个文件（exe 在前，报错信息按这个顺序说）。 */
const artifacts = ["zokey.exe", "zokey_shell_ext.dll"];

const mb = (bytes) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;

if (process.platform !== "win32") {
  console.error(`✗ 不支持的平台：${process.platform}（本仓库只发 Windows x64）`);
  process.exit(1);
}

// ---------- 版本号一致性：交给 bump-version 判，别在这里复制第二套规则 ----------

try {
  execFileSync(process.execPath, [join(root, "scripts", "bump-version.mjs"), "--check"], {
    cwd: root,
    stdio: ["ignore", "inherit", "inherit"],
  });
} catch {
  console.error(
    "\n✗ 各处版本号不一致，先统一再打包。\n" +
      "  用 `node scripts/bump-version.mjs` 一次改完，别手改单个文件。"
  );
  process.exit(1);
}

// ---------- 产物预检：缺文件时说清怎么补 ----------

const missing = artifacts.filter((file) => !existsSync(join(releaseDir, file)));
if (missing.length > 0) {
  console.error(
    `✗ ${releaseDir} 里缺：${missing.join("、")}\n` +
      "  一步到位：npm run pack\n" +
      "  只补 DLL：cargo build --release -p zokey-shell-ext（在 src-tauri 下跑）\n" +
      "  只补 exe：npm run tauri build -- --no-bundle"
  );
  process.exit(1);
}

// ---------- 打包 ----------

const tar = join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe");
const bin = existsSync(tar) ? tar : "tar";

const out = join(releaseDir, `${name}.zip`);
if (existsSync(out)) {
  try {
    unlinkSync(out);
  } catch {
    console.error(`✗ 旧产物删不掉，可能正被资源管理器/压缩软件占着：${out}`);
    process.exit(1);
  }
}

// 套一层同名目录：解压出来是一个文件夹，而不是把 zokey.exe 直接撒进下载目录
const stage = join(releaseDir, ".pack", name);
rmSync(join(releaseDir, ".pack"), { recursive: true, force: true });
mkdirSync(stage, { recursive: true });
for (const file of artifacts) {
  cpSync(join(releaseDir, file), join(stage, file));
}

execFileSync(bin, ["-a", "-c", "-f", out, "-C", join(releaseDir, ".pack"), name], {
  stdio: "inherit",
});
rmSync(join(releaseDir, ".pack"), { recursive: true, force: true });

// ---------- 汇报 ----------

const built = statSync(join(releaseDir, "zokey.exe")).mtime;
const pad = (n) => String(n).padStart(2, "0");
const stamp = `${pad(built.getMonth() + 1)}-${pad(built.getDate())} ${pad(built.getHours())}:${pad(
  built.getMinutes()
)}`;

console.log(`✓ ${out}`);
console.log(`  zokey.exe ${mb(statSync(join(releaseDir, "zokey.exe")).size)}（构建于 ${stamp}）`);
console.log(
  `  zokey_shell_ext.dll ${mb(statSync(join(releaseDir, "zokey_shell_ext.dll")).size)}` +
    ` → zip ${mb(statSync(out).size)}`
);
console.log(`  下一步：提交并打 tag v${version}，推 tag 后 CI 会把它挂到 GitHub Release`);
