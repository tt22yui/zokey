#!/usr/bin/env node
/**
 * 版本号只有一份，但它散在 3 套生态、6 个位置里：
 *   package.json / package-lock.json / tauri.conf.json /
 *   Cargo.toml / Cargo.lock / shell-ext/Cargo.toml（+ 同一个 Cargo.lock 里的扩展包）
 * 手抄必漏，所以统一走这里。
 *
 *   node scripts/bump-version.mjs --check     # 只读，打印各处版本，不一致退出码 1
 *   node scripts/bump-version.mjs             # patch（默认）
 *   node scripts/bump-version.mjs minor
 *   node scripts/bump-version.mjs 0.2.5
 *
 * npm 管的两个文件交给 `npm version --no-git-tag-version` 改（它同时写顶层和
 * packages[""] 两处，手改容易把锁文件写坏）；其余按行级替换，不重排格式。
 */
import fs from "node:fs";
import path from "node:path";
import { execSync } from "node:child_process";

const root = path.resolve(import.meta.dirname, "..");
const read = (p) => fs.readFileSync(path.join(root, p), "utf8");
const write = (p, s) => fs.writeFileSync(path.join(root, p), s);

const SEMVER = /^(\d+)\.(\d+)\.(\d+)/;

function readAll() {
  const pkg = JSON.parse(read("package.json"));
  const lock = JSON.parse(read("package-lock.json"));
  const conf = JSON.parse(read("src-tauri/tauri.conf.json"));
  const cargo = read("src-tauri/Cargo.toml");
  const cargoLock = read("src-tauri/Cargo.lock");
  const extCargo = read("src-tauri/shell-ext/Cargo.toml");

  const cargoVer = (cargo.match(/^\[package\][\s\S]*?^version = "([^"]+)"/m) || [])[1];
  const extVer = (extCargo.match(/^\[package\][\s\S]*?^version = "([^"]+)"/m) || [])[1];
  // 这个仓库 autocrlf=true，checkout 出来的文件是 CRLF，所以换行要写成 \r?\n
  const lockBlock = cargoLock.match(/^name = "zokey"\r?\nversion = "([^"]+)"/m);
  const extLockBlock = cargoLock.match(/^name = "zokey-shell-ext"\r?\nversion = "([^"]+)"/m);

  return {
    "package.json": pkg.version,
    "package-lock.json": lock.version,
    "package-lock.json · packages[\"\"]": lock.packages?.[""]?.version,
    "src-tauri/tauri.conf.json": conf.version,
    "src-tauri/Cargo.toml": cargoVer,
    "src-tauri/shell-ext/Cargo.toml": extVer,
    "src-tauri/Cargo.lock": lockBlock?.[1],
    "src-tauri/Cargo.lock · zokey-shell-ext": extLockBlock?.[1]
  };
}

function check() {
  const all = readAll();
  const entries = Object.entries(all);
  const base = entries[0][1];
  const bad = entries.filter(([, v]) => v !== base);

  for (const [where, v] of entries) {
    console.log(`${v === base ? "  ok " : "  !! "} ${String(v ?? "读不到").padEnd(10)} ${where}`);
  }
  if (bad.length) {
    console.error(`\n版本号不一致或读不到：基准 ${base}`);
    for (const [where, v] of bad) console.error(`  ${v ?? "读不到"} ← ${where}`);
    console.error("先统一再发版。");
    process.exit(1);
  }
  console.log(`\n一致：${base}`);
}

function nextVersion(arg, current) {
  const m = current.match(SEMVER);
  if (!m) throw new Error(`当前版本号读不懂：${current}`);
  const [major, minor, patch] = m.slice(1).map(Number);

  if (!arg || arg === "patch") return `${major}.${minor}.${patch + 1}`;
  if (arg === "minor") return `${major}.${minor + 1}.0`;
  if (arg === "major") return `${major + 1}.0.0`;
  if (/^\d+\.\d+\.\d+(-[\w.]+)?$/.test(arg)) return arg;
  throw new Error(`参数不认：${arg}。只接受 patch / minor / major / 0.2.5`);
}

function bump(arg) {
  const before = readAll();
  const values = Object.values(before);
  if (new Set(values).size !== 1 || values.some((v) => !v)) {
    console.error("版本号本来就不一致，先修好再升（node scripts/bump-version.mjs --check）");
    process.exit(1);
  }
  const from = values[0];
  const to = nextVersion(arg, from);

  // npm 管的两个：让 npm 自己写，锁文件格式不会跑偏。
  // npm 会在工作区不干净时拒绝执行，报错很含糊，这里翻译成人话。
  try {
    execSync(`npm version ${to} --no-git-tag-version --allow-same-version`, {
      cwd: root,
      stdio: "pipe"
    });
  } catch (err) {
    const msg = String(err?.stderr ?? "") + String(err?.message ?? "");
    if (msg.includes("working directory not clean") || msg.includes("Git working directory")) {
      console.error("工作区有未提交的改动，npm 拒绝升版本号。");
      console.error("按 AGENTS.md 硬规则 4 先处理：一起发 / 先单独提交 / 先撤掉 / 取消发布。");
      process.exit(1);
    }
    throw err;
  }

  // tauri.conf.json：只替换顶层那一个
  const conf = read("src-tauri/tauri.conf.json");
  write("src-tauri/tauri.conf.json", conf.replace(`"version": "${from}"`, `"version": "${to}"`));

  // Cargo.toml：[package] 段里的 version
  const cargo = read("src-tauri/Cargo.toml");
  write("src-tauri/Cargo.toml", cargo.replace(/^(\[package\][\s\S]*?^version = ")[^"]+(")/m, `$1${to}$2`));

  // 进程内扩展是 workspace 成员，版本号跟主程序一起走
  const extCargo = read("src-tauri/shell-ext/Cargo.toml");
  write(
    "src-tauri/shell-ext/Cargo.toml",
    extCargo.replace(/^(\[package\][\s\S]*?^version = ")[^"]+(")/m, `$1${to}$2`)
  );

  // Cargo.lock：name = "zokey" / "zokey-shell-ext" 各自紧跟的那一行
  let lock = read("src-tauri/Cargo.lock");
  lock = lock.replace(/^(name = "zokey"\r?\nversion = ")[^"]+(")/m, `$1${to}$2`);
  lock = lock.replace(/^(name = "zokey-shell-ext"\r?\nversion = ")[^"]+(")/m, `$1${to}$2`);
  write("src-tauri/Cargo.lock", lock);

  console.log(`\n${from} → ${to}\n`);
  const after = readAll();
  let ok = true;
  for (const [where, v] of Object.entries(after)) {
    const good = v === to;
    if (!good) ok = false;
    console.log(`${good ? "  ok " : "  !! "} ${String(v ?? "读不到").padEnd(10)} ${where}`);
  }
  if (!ok) {
    console.error("\n有位置没写进去，停下来手查。");
    process.exit(1);
  }
  console.log("\n下一步：git add 这几个文件 → git commit -m \"chore(release): v" + to + '"');
}

const args = process.argv.slice(2);
if (args.includes("--check") || args.includes("-c")) check();
else bump(args.find((a) => !a.startsWith("-")));
