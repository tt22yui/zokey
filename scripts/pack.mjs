/**
 * 出包：把 `src-tauri/target/release` 里的产物打成发布用的四样东西。
 *
 *   ZoKey-v<ver>-win64.zip    解压即用（里面是同名文件夹，含 exe 与右键菜单 DLL）
 *   ZoKey-v<ver>-win64.exe    在线更新的载荷（裸 exe）
 *   ZoKey-v<ver>-win64.dll    在线更新的载荷（裸 DLL）
 *   latest.json               更新清单，客户端读 `releases/latest/download/latest.json`
 *
 * 为什么必须两个文件一起发：`zokey_shell_ext.dll` 得和 exe **同目录**，资源管理器才按文件名
 * 加载得到进程内右键菜单。只发 exe 会静默退化成注册表静态动词 —— 没有多选上限那套能力。
 * 在线更新同理：只换 exe 会让新主程序配着旧扩展跑，所以清单里列两项、各自带 sha256。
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
import { createHash } from "node:crypto";
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  statSync,
  unlinkSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = join(root, "src-tauri");
const releaseDir = join(tauriDir, "target", "release");

/**
 * 更新通道所在仓库（`owner/repo`）。**和 `src-tauri/src/update.rs` 的 `UPDATE_REPO`
 * 必须一致** —— 客户端按那个常量去 `releases/latest/download/latest.json` 取清单，
 * 这里的用途是把清单里的载荷地址拼成同一个仓库的 Release 下载链接。
 */
const UPDATE_REPO = "tt22yui/zokey";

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

// ---------- 在线更新：载荷 + 清单 ----------

/** 载荷的绝对地址：`.../releases/download/v<ver>/<file>`，tag 与版本号同形。 */
const payloadUrl = (fileName) =>
  `https://github.com/${UPDATE_REPO}/releases/download/v${version}/${fileName}`;

/**
 * Release 的一句话标题，取自 CHANGELOG 的 `## v<版本> — 标题`。
 *
 * 只是为了让更新弹窗里能显示一句人话；CHANGELOG 还没写这一段（本地先出包）就留空，
 * 界面会退回只显示版本号。
 */
function changelogTitle() {
  try {
    const text = readFileSync(join(root, "CHANGELOG.md"), "utf8");
    const match = new RegExp(`^##\\s+v?${version.replace(/\./g, "\\.")}\\s*[—-]\\s*(.+)$`, "m").exec(
      text
    );
    return match ? match[1].trim() : "";
  } catch {
    return "";
  }
}

const payloads = artifacts.map((file) => {
  const source = join(releaseDir, file);
  const ext = file.slice(file.lastIndexOf("."));
  const out = join(releaseDir, `${name}${ext}`);
  copyFileSync(source, out);
  const bytes = readFileSync(source);
  return {
    name: file,
    url: payloadUrl(`${name}${ext}`),
    sha256: createHash("sha256").update(bytes).digest("hex"),
    size: bytes.length,
  };
});

const manifest = {
  version,
  notes: changelogTitle(),
  pub_date: new Date().toISOString(),
  files: payloads,
};
const manifestPath = join(releaseDir, "latest.json");
writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n", "utf8");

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
for (const payload of payloads) {
  console.log(`✓ ${name}${payload.name.slice(payload.name.lastIndexOf("."))}  sha256 ${payload.sha256.slice(0, 12)}…`);
}
console.log(`✓ latest.json  v${version}${manifest.notes ? ` · ${manifest.notes}` : ""}`);
console.log(`  下一步：提交并打 tag v${version}，推 tag 后 CI 会把这四样挂到 GitHub Release`);
