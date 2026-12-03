//! 在线更新：从 GitHub Releases 取新版本，**原地替换 exe 与右键菜单 DLL**。
//!
//! 通道只有一个：`https://github.com/<owner>/<repo>/releases/latest/download/latest.json`。
//! 清单与两个载荷（裸 exe、裸 dll）由 `scripts/pack.mjs` 产出、`.github/workflows/release.yml`
//! 在打 tag 时挂到 Release 上。`releases/latest/download/<asset>` 走的是 GitHub 的
//! 「最新正式 Release」跳转，**不经过 API**，所以不吃匿名 60 次/小时的配额。
//!
//! 为什么不用 `tauri-plugin-updater`：
//!
//! 它的 Windows 安装环节是「跑 NSIS 安装器」——安装器会按自己的默认目录装，而本程序的配置
//! （`menu.json`、`icons/`、`disabled/`）是**跟着 exe 走**的。装到别的目录，用户下次打开
//! 看到的是空菜单，等于「设置丢了」。所以这里自己做：清单 → 下载到**同目录** →
//! 起一个替换器等旧进程退出 → 换位 → 重启。exe 路径一个字节都不变，旁边的配置自然还在。
//!
//! 为什么载荷是「两个裸文件」而不是一个 zip：
//!
//! `zokey_shell_ext.dll` 必须和 exe 同目录，只换 exe 会让新的主程序配着旧的扩展跑 ——
//! 扩展是有版本的（CLSID、菜单结构都可能变），混着用迟早出事。两个文件各自带 sha256，
//! 校验、换位都能单独判成败；引 `zip` 只为解包反而多一层依赖和一处解压出错面。
//!
//! 安全边界：清单里的 `sha256` 只防「传了一半」和「拿错了文件」，**不构成防篡改**——
//! 清单和载荷在同一个 Release 里，能改 Release 的人能同时改两者。真正的可信边界是
//! 「谁有那个仓库的写权限」，也就是 GitHub 账号本身。

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// 更新通道所在仓库（`owner/repo`）。
///
/// 换仓库时，这里和 `scripts/pack.mjs` 的 `UPDATE_REPO` **两处要一起改**：
/// 那边负责把清单里的载荷地址拼成这个仓库的 Release 下载链接，这边负责去同一条路径取。
pub const UPDATE_REPO: &str = "tt22yui/zokey";

/// 清单地址。
///
/// 允许用环境变量 `ZOKEY_UPDATE_BASE` 覆盖「清单所在的目录」，只为两件事：本机联调
/// （起个静态服务临时当更新源，不用真的发一个版本），以及哪天换源能应急切。
/// 正常使用别设它。
pub fn manifest_url() -> String {
    match std::env::var("ZOKEY_UPDATE_BASE") {
        Ok(custom) if !custom.trim().is_empty() => {
            format!("{}/latest.json", custom.trim().trim_end_matches('/'))
        }
        _ => format!("https://github.com/{UPDATE_REPO}/releases/latest/download/latest.json"),
    }
}

/// 请求头里的 UA。GitHub 对没有 UA 的请求会直接 403，自己写一个也便于在访问日志里认出来。
const USER_AGENT: &str = concat!("ZoKey/", env!("CARGO_PKG_VERSION"));

/// 单个载荷的体积上限。正常包 exe 4~5 MB、dll 0.3 MB；这里只是给「清单被写坏 /
/// 指到一个巨大文件」一个止损点：超过就中止并删掉半成品，避免把用户磁盘写满。
const MAX_PACKAGE_BYTES: u64 = 200 * 1024 * 1024;

/// 落地文件的后缀段。用 `<名>.new.exe` 而不是 `<名>.exe.new`：**扩展名必须还是原样的**，
/// 否则资源管理器、杀软、各种「用 shell 打开」的路径都会因为未知扩展名拒绝它。
const STAGED_TAG: &str = "new";
const BACKUP_TAG: &str = "old";

/// 查清单不能等太久：用户点了按钮就盯着看，网络不通时要尽快给个说法。
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

/// 每搬多少字节发一次进度。256KB 是「够平滑又不刷爆 IPC」的折中。
const PROGRESS_STEP: u64 = 256 * 1024;

/* ============================== 文件名互推 ============================== */

/// 拆出「主名 + 扩展名」，`zokey.exe` → (`zokey`, `exe`)，无扩展名时后半为 `None`。
fn split_name(path: &Path) -> (String, Option<String>) {
    let stem = path
        .file_stem()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "zokey".to_string());
    let ext = path.extension().map(|n| n.to_string_lossy().to_string());
    (stem, ext)
}

fn join_name(stem: &str, tag: Option<&str>, ext: Option<&str>) -> String {
    let mut name = stem.to_string();
    if let Some(tag) = tag {
        name.push('.');
        name.push_str(tag);
    }
    if let Some(ext) = ext {
        name.push('.');
        name.push_str(ext);
    }
    name
}

/// 某个正式文件对应的下载落地名：`zokey.exe` → `zokey.new.exe`。
fn staged_path(target: &Path) -> PathBuf {
    let (stem, ext) = split_name(target);
    target.with_file_name(join_name(&stem, Some(STAGED_TAG), ext.as_deref()))
}

/// 落地名反推正式名：`zokey.new.exe` → `zokey.exe`。
///
/// 反推而不是查表，是为了让「用户把 exe 改过名」也能正常工作：换位后还是他自己那个名字。
fn target_name_of(staged: &Path) -> String {
    let (stem, ext) = split_name(staged);
    let stem = stem
        .strip_suffix(&format!(".{STAGED_TAG}"))
        .unwrap_or(&stem)
        .to_string();
    join_name(&stem, None, ext.as_deref())
}

/* ============================== 清单与版本 ============================== */

#[derive(Debug, Deserialize)]
struct ManifestFile {
    /// 落地文件名，只允许纯文件名（不许带目录）。缺省时按 url 的最后一段取。
    #[serde(default)]
    name: String,
    url: String,
    /// 小写十六进制，整份文件的 sha256
    sha256: String,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    /// 目标版本，`1.1.3` 或 `v1.1.3` 都认
    version: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    pub_date: String,
    /// 要替换的文件集合。**新格式**。
    #[serde(default)]
    files: Vec<ManifestFile>,
    /// 单文件写法（兼容 zgit 那套清单）：等价于 files 里只有一项。
    #[serde(default)]
    url: String,
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    size: u64,
}

/// 一个待下载的载荷。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Payload {
    /// 落地文件名（`zokey.exe` / `zokey_shell_ext.dll`）
    pub name: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

/// 给前端看的更新信息。不含下载地址（那是实现细节，界面用不上）。
///
/// `rename_all = "camelCase"`：与 `src/lib/types.ts` 的逐字段命名保持一致（`pub_date` → `pubDate`）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: String,
    /// 所有载荷的字节数之和；清单没写 size 时为 0（界面只说「正在下载」不给百分比）
    pub size: u64,
    pub pub_date: String,
    /// 载荷清单。下载用，前端不需要。
    #[serde(skip_serializing)]
    pub payloads: Vec<Payload>,
}

/// 把 `1.1.3` / `v1.1.3` 解析成可比较的三段数字。
///
/// 只支持三段纯数字：本项目发版就是 `x.y.z`，引 `semver` 只为这点用不值。
/// 预发布标签（`-beta`）会被忽略，`1.2.0-beta` 与 `1.2.0` 视为同版本。
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    // 砍掉 `-beta.1` / `+build` 这类后缀
    let core = text.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// 远端是否比本地新。任一侧解析不出来就一律返回 false——宁可不更新，
/// 也不要因为一个畸形版本号把界面刷成「有新版本」。
pub fn is_newer(remote: &str, local: &str) -> bool {
    match (parse_version(remote), parse_version(local)) {
        (Some(remote), Some(local)) => remote > local,
        _ => false,
    }
}

/// 落地文件名是否安全：必须是纯文件名，不许带目录、不许是 `..`。
///
/// 清单来自网络，`name` 直接当路径用等于把「往哪儿写」交给远端 —— 必须拦住。
fn safe_name(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return None;
    }
    // 只认真实文件名：`Path::file_name` 对 `..`、带分隔符的串都会返回 None 或不同结果
    let path = Path::new(name);
    if path.file_name().map(|n| n.to_string_lossy() == name) != Some(true) {
        return None;
    }
    Some(name.to_string())
}

/// 把清单文本解析成「要不要更新」。
///
/// 抽成纯函数是为了可测：`check` 要真的发 HTTP，测试里只该验证判断逻辑。
/// `relative_base` 是清单所在目录，用来补全相对地址的载荷链接。
pub fn parse_manifest(
    text: &str,
    current: &str,
    relative_base: &str,
) -> Result<Option<UpdateInfo>, String> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|err| format!("更新清单格式不对：{err}"))?;
    if !is_newer(&manifest.version, current) {
        return Ok(None);
    }

    // 单文件写法折成 files，后面只按一种形状处理
    let raw_files = if manifest.files.is_empty() {
        if manifest.url.trim().is_empty() {
            Vec::new()
        } else {
            vec![ManifestFile {
                name: String::new(),
                url: manifest.url.clone(),
                sha256: manifest.sha256.clone(),
                size: manifest.size,
            }]
        }
    } else {
        manifest
            .files
            .iter()
            .map(|f| ManifestFile {
                name: f.name.clone(),
                url: f.url.clone(),
                sha256: f.sha256.clone(),
                size: f.size,
            })
            .collect()
    };
    if raw_files.is_empty() {
        return Err("更新清单里没有任何文件".to_string());
    }

    let base = relative_base.trim_end_matches('/');
    let https_base = base.trim_start().starts_with("https://");
    let mut payloads = Vec::with_capacity(raw_files.len());
    let mut total = 0u64;

    for file in raw_files {
        let url = file.url.trim();
        if url.is_empty() || file.sha256.trim().is_empty() {
            return Err("更新清单缺少 url / sha256".to_string());
        }
        let url = if url.starts_with("http://") || url.starts_with("https://") {
            url.to_string()
        } else {
            format!("{base}/{}", url.trim_start_matches('/'))
        };
        /*
         * 不许「https 清单 → http 载荷」的降级。
         *
         * 生产清单一定是 https 取回来的，里面的绝对地址若退回明文，载荷就变成可被沿途
         * 替换的（sha256 能发现篡改，但那是「下载完才报错」的下下策）。本机联调走
         * `ZOKEY_UPDATE_BASE`，base 本身就是 http，这条规则不拦。
         */
        if https_base && url.starts_with("http://") {
            return Err(format!("更新包地址必须使用 https（清单给出的地址：{url}）"));
        }

        let name = if file.name.trim().is_empty() {
            url.rsplit('/').next().unwrap_or("").to_string()
        } else {
            file.name.trim().to_string()
        };
        let name = safe_name(&name)
            .ok_or_else(|| format!("更新清单里的文件名不安全（{name}），已中止"))?;

        total += file.size;
        payloads.push(Payload {
            name,
            url,
            sha256: file.sha256.trim().to_string(),
            size: file.size,
        });
    }

    // 没有 exe 的清单等于没法更新主程序：宁可报错，也别做半套
    if !payloads.iter().any(|p| p.name.to_ascii_lowercase().ends_with(".exe")) {
        return Err("更新清单里没有 exe，无法更新主程序".to_string());
    }

    Ok(Some(UpdateInfo {
        version: manifest
            .version
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string(),
        current: current.to_string(),
        notes: manifest.notes,
        size: total,
        pub_date: manifest.pub_date,
        payloads,
    }))
}

/// 清单所在目录（相对地址的基准）。
fn base_of(url: &str) -> String {
    match url.rfind('/') {
        Some(index) => url[..index].to_string(),
        None => url.to_string(),
    }
}

/// 查清单：拉 `latest.json`，判断要不要更新。
///
/// 返回 `Ok(None)` 表示「已经是最新」；取不到清单、格式不对、服务器报错都是 `Err`
/// （自动探测那条路会把 `Err` 静默丢掉，静默是刻意的：启动时不该弹网络错误）。
pub fn check(current: &str) -> Result<Option<UpdateInfo>, String> {
    let url = manifest_url();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(PROBE_TIMEOUT))
        .http_status_as_error(false)
        .build()
        .into();

    let mut response = agent
        .get(&url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|err| format!("连不上更新通道（{url}）：{err}"))?;

    let status = response.status().as_u16();
    let text = response
        .body_mut()
        .read_to_string()
        .map_err(|err| format!("读不到更新清单：{err}"))?;

    match status {
        200 => parse_manifest(&text, current, &base_of(&url)),
        404 => Err(format!(
            "更新通道上还没有 latest.json（{url}）——可能还没发过带清单的版本"
        )),
        other => Err(format!("更新通道返回 HTTP {other}（{url}）")),
    }
}

/// 在后台线程里跑 `check`，最多等 [`PROBE_TIMEOUT`]。
///
/// 用线程而不是 async：`ureq` 是阻塞的，丢进 `spawn_blocking` 也照样占一个线程。
pub fn check_with_timeout(current: String) -> Option<Result<Option<UpdateInfo>, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(check(&current));
    });
    // 给一点余量：`check` 自己的 8 秒是「整个 HTTP 交换」，包括解析与重定向
    rx.recv_timeout(PROBE_TIMEOUT + Duration::from_secs(2)).ok()
}

/* ============================== 下载与校验 ============================== */

/// 程序目录是否可写。
///
/// 不可写（放在 `Program Files`、或目录受管）时连临时文件都落不下来；这时候直接说清楚，
/// 别让用户对着「拒绝访问」猜。真试写一个探针文件，网络盘 / ACL 都能识别。
fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".zokey-write-check");
    match fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 下载进度（`update:progress` 事件的载荷）。
///
/// 只带「阶段 + 已拷字节 + 总字节」这种最原始的量：百分比、MB 文案都交给前端算，
/// 免得两边各算一套再对不上。`phase` 是三段式：
/// `download`（搬字节）→ `verify`（校验 sha256）→ `launch`（起替换器）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub phase: &'static str,
    pub copied: u64,
    pub total: u64,
}

/// 下载全部载荷到**程序目录**里的 `.new.<ext>`，边下边算 sha256。
///
/// 直接落在程序目录而不是 `%TEMP%`：`rename` 跨卷会退化成「复制 + 删除」，
/// 既慢又不是原子的。
pub fn stage_with_progress(
    info: &UpdateInfo,
    on_progress: &mut dyn FnMut(UpdateProgress),
) -> Result<Vec<PathBuf>, String> {
    let dir = crate::paths::base();
    if !dir_writable(&dir) {
        return Err("程序目录不可写，无法自动更新。请手动下载新版本解压覆盖".to_string());
    }

    let total: u64 = info.payloads.iter().map(|p| p.size).sum();
    let mut done = 0u64;
    let mut staged = Vec::with_capacity(info.payloads.len());

    for payload in &info.payloads {
        let target = dir.join(&payload.name);
        let staged_path = staged_path(&target);
        download_to(payload, &staged_path, total, done, on_progress)?;
        done += payload.size;
        staged.push(staged_path);
    }

    // 收尾用满格：前端据此把条子画满再走「准备重启」
    on_progress(UpdateProgress { phase: "verify", copied: done, total: total.max(done) });
    Ok(staged)
}

/// 真正搬字节的那一步：`payload.url` → `target`，边写边算 sha256。
///
/// 与 [`stage_with_progress`] 拆开是为了可测：后者依赖 `current_exe()`，
/// 测试里没法指到临时目录，也不该真的去访问程序目录。
fn download_to(
    payload: &Payload,
    target: &Path,
    total: u64,
    base_done: u64,
    on_progress: &mut dyn FnMut(UpdateProgress),
) -> Result<(), String> {
    if payload.size > MAX_PACKAGE_BYTES {
        return Err(format!(
            "更新包过大（清单声明 {} MB，上限 {} MB），已中止",
            payload.size / 1024 / 1024,
            MAX_PACKAGE_BYTES / 1024 / 1024
        ));
    }

    // 下载不能设 `timeout_global`：它把「读完 body」也算在内，慢网下会被误杀。
    // 只约束「连上」和「单次读」，卡住的连接靠 `timeout_per_read` 兜底。
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .build()
        .into();

    let mut response = agent
        .get(&payload.url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|err| format!("连不上更新包地址（{}）：{err}", payload.url))?;

    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("下载更新包失败：HTTP {status}（{}）", payload.url));
    }

    // 清单里写了 size 就以清单为准（它能覆盖「服务器没给 Content-Length」的情况）
    let declared = response.body().content_length().unwrap_or(0);
    let file_total = if payload.size > 0 { payload.size } else { declared };
    let grand_total = total.max(base_done + file_total);

    let mut output = fs::File::create(target)
        .map_err(|err| format!("写不进程序目录 {}：{err}", target.display()))?;

    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut copied = 0u64;
    let mut last_reported = 0u64;
    // 每个文件起点都发一次：换到下一个文件时进度条不会突然卡住
    on_progress(UpdateProgress { phase: "download", copied: base_done, total: grand_total });

    let mut input = response.body_mut().as_reader();
    let result = (|| -> std::io::Result<()> {
        loop {
            let read = input.read(&mut buf)?;
            if read == 0 {
                break;
            }
            copied += read as u64;
            /*
             * 以**实际读到**的字节为准再判一次：清单可以不写 size（或写小），
             * 只信声明值等于把上限交给远端决定。
             */
            if copied > MAX_PACKAGE_BYTES {
                return Err(std::io::Error::other(format!(
                    "更新包超过 {} MB 上限，已中止",
                    MAX_PACKAGE_BYTES / 1024 / 1024
                )));
            }
            hasher.update(&buf[..read]);
            output.write_all(&buf[..read])?;
            if copied - last_reported >= PROGRESS_STEP {
                last_reported = copied;
                on_progress(UpdateProgress {
                    phase: "download",
                    copied: base_done + copied,
                    total: grand_total.max(base_done + copied),
                });
            }
        }
        output.flush()
    })();
    if let Err(err) = result {
        let _ = fs::remove_file(target);
        return Err(format!("下载中断：{err}"));
    }
    drop(output);

    if payload.size > 0 && copied != payload.size {
        let _ = fs::remove_file(target);
        return Err(format!(
            "更新包大小对不上（清单 {} 字节，实际 {copied} 字节），可能正在上传",
            payload.size
        ));
    }

    let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !actual.eq_ignore_ascii_case(payload.sha256.trim()) {
        let _ = fs::remove_file(target);
        return Err(format!("「{}」校验失败（sha256 不符），已丢弃", payload.name));
    }
    // 收尾补一条满格：包小于 PROGRESS_STEP 时中间一条进度都没有，进度条会一直停在起点
    on_progress(UpdateProgress {
        phase: "download",
        copied: base_done + copied,
        total: grand_total.max(base_done + copied),
    });
    Ok(())
}

/* ============================== 换位与重启 ============================== */

/// 把一组落地文件换到正式位置，返回 exe 的最终路径。
///
/// 顺序上 **exe 放最后**：其余文件（DLL）先换，万一失败至少主程序没被换掉，
/// 用户手上还是一个版本一致的程序。
///
/// 返回的第二个值是「没能换掉的文件」，用于替换器进程给用户一个说法：
/// `zokey_shell_ext.dll` 被资源管理器加载着时，rename 可能一直失败，
/// 那时新的右键菜单要等资源管理器重启才生效 —— 不算更新失败，但得讲清楚。
pub fn swap_all(staged: &[PathBuf]) -> (Option<PathBuf>, Vec<String>) {
    let mut ordered: Vec<&PathBuf> = staged.iter().filter(|p| !is_exe(p)).collect();
    ordered.extend(staged.iter().filter(|p| is_exe(p)));
    let mut exe_target = None;
    let mut failed = Vec::new();

    for file in ordered {
        match swap_one(file) {
            Ok(target) => {
                if is_exe(&target) {
                    exe_target = Some(target);
                }
            }
            Err(err) => failed.push(err),
        }
    }
    (exe_target, failed)
}

fn is_exe(path: &Path) -> bool {
    path.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false)
}

/// 单个文件换位：`<名>.new.<ext>` → `<名>.<ext>`，旧文件先备份再删。
///
/// 任何一步失败都尽量把现场还原成能用的状态：最坏情况下用户手上还有一个
/// `<名>.old.<ext>`，手动改个名就能回去。
fn swap_one(staged: &Path) -> Result<PathBuf, String> {
    let dir = staged.parent().ok_or_else(|| "取不到程序目录".to_string())?;
    let target_name = target_name_of(staged);
    let (stem, ext) = split_name(Path::new(&target_name));
    let backup = dir.join(join_name(&stem, Some(BACKUP_TAG), ext.as_deref()));
    let target = dir.join(&target_name);

    // 上一轮留下的备份先清掉。删不掉不算错——可能正被别的进程占着。
    let _ = fs::remove_file(&backup);

    let had_target = target.exists();
    if had_target {
        fs::rename(&target, &backup).map_err(|err| format!("备份 {target_name} 失败：{err}"))?;
    }

    // 旧进程刚退出时文件句柄可能还没完全释放，rename 会短暂报「拒绝访问」。
    // 重试几次比直接失败体面得多；被资源管理器加载着的 DLL 可能要等更久。
    let mut last = None;
    for attempt in 0..10 {
        match fs::rename(staged, &target) {
            Ok(()) => {
                let _ = fs::remove_file(&backup);
                return Ok(target);
            }
            Err(err) => {
                last = Some(err);
                std::thread::sleep(Duration::from_millis(120 + attempt * 80));
            }
        }
    }

    // 换位失败：把备份改回去，至少保证用户还能用原来的
    if had_target {
        let _ = fs::rename(&backup, &target);
    }
    Err(format!(
        "{target_name} 替换失败：{}",
        last.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// 起替换器：新 exe 以 `--apply-update <当前 pid>` 自我启动，本进程随后退出。
///
/// 不自替换是因为 Windows 不允许覆盖一个正在运行的 exe；但**允许重命名**
/// 一个正在运行的 exe，所以替换器可以先等旧进程死透，再改名换位。
pub fn launch_replacer(staged_exe: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let mut command = std::process::Command::new(staged_exe);
    command.arg("--apply-update").arg(pid.to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW：debug 构建带控制台，不加会闪一个黑框
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("启动替换器失败：{err}"))
}

/// 等旧进程退出。
#[cfg(windows)]
fn wait_for_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
    };

    if pid == 0 {
        return;
    }
    // SAFETY: 只是拿一个同步句柄，不会碰对方的内存。拿不到（进程已退出/无权限）就
    // 直接往下走——反正换位时会重试。
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            // 无限等待直到对方退出。返回码不影响后续流程。
            let _ = WaitForSingleObject(handle, INFINITE);
            let _ = CloseHandle(handle);
        }
    }
    // 句柄关闭后系统还可能留着文件句柄一小会儿，给个缓冲
    std::thread::sleep(Duration::from_millis(150));
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32) {}

/// 启动换位后的正式 exe。
pub fn relaunch(target: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new(target);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("启动新版本失败：{err}"))
}

/// `--relaunch <pid>`：等旧进程退出，再把同一个 exe 启动起来。
///
/// 不能直接 `spawn` 自己：WebView2 的用户数据目录这时还在本进程手里，新进程会撞车 →
/// 用户看到的会是「点了重启，程序没了」。
pub fn run_relauncher(wait_pid: u32) {
    wait_for_exit(wait_pid);

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if let Err(err) = relaunch(&exe) {
        crate::dialog::alert(
            "佐键 · 重启失败",
            &format!("{err}\n\n请手动打开：\n{}", exe.display()),
        );
    }
    std::process::exit(0);
}

/// `--apply-update <pid>` 的完整流程。只在替换器进程里跑，不初始化任何状态。
///
/// 这个进程**必须跳过后续的所有初始化**（不建窗口、不抢单实例锁），它要做的是等旧进程
/// 退出 —— 此时程序目录还被对方用着。
pub fn run_replacer(wait_pid: u32) {
    wait_for_exit(wait_pid);

    let self_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            crate::dialog::alert("佐键 · 更新失败", &format!("取不到自身路径：{err}"));
            std::process::exit(1);
        }
    };

    // 同目录下的 `.new.*` 就是本轮下载的全部载荷
    let dir = match self_path.parent() {
        Some(dir) => dir.to_path_buf(),
        None => {
            crate::dialog::alert("佐键 · 更新失败", "取不到程序目录");
            std::process::exit(1);
        }
    };
    let staged = collect_staged(&dir);
    if staged.is_empty() {
        crate::dialog::alert("佐键 · 更新失败", "没有找到下载好的新版本文件");
        std::process::exit(1);
    }

    let (exe_target, failed) = swap_all(&staged);
    let Some(target) = exe_target else {
        crate::dialog::alert(
            "佐键 · 更新失败",
            &format!(
                "{}\n\n原版本没有被破坏，重新打开原来的 exe 即可。",
                failed.join("\n")
            ),
        );
        std::process::exit(1);
    };

    if let Err(err) = relaunch(&target) {
        crate::dialog::alert(
            "佐键 · 更新完成但启动失败",
            &format!("{err}\n\n请手动打开：\n{}", target.display()),
        );
        std::process::exit(0);
    }

    // 主程序起来了，再把「没换掉的那几个」告诉用户 —— 最常见的是 DLL 还被资源管理器
    // 加载着。这时程序本身已经是新版，只是右键菜单那部分要等资源管理器重启。
    if !failed.is_empty() {
        crate::dialog::alert(
            "佐键 · 部分文件未能替换",
            &format!(
                "{}\n\n程序已更新到新版本；重启资源管理器（或重新登录）后，右键菜单扩展才会换成新版。",
                failed.join("\n")
            ),
        );
    }
    std::process::exit(0);
}

/// 找出目录里本轮下载的 `.new.<ext>` 文件。
///
/// 认「`.new.` 出现在主名尾部」这一条，就不再需要清单参与：替换器只关心现场有什么。
fn collect_staged(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let marker = format!(".{STAGED_TAG}.");
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase().contains(&marker))
                    .unwrap_or(false)
        })
        .collect()
}

/// 启动时清理上一轮可能残留的下载文件。
///
/// **只删 `.new.*`，不删 `.old.*`**：后者是用户的回滚保险，万一是新版本本身有问题，
/// 把 `.old.*` 改个名就能回去；启动时顺手删掉等于把这条退路堵死。
pub fn cleanup_leftovers() {
    let dir = crate::paths::base();
    for path in collect_staged(&dir) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_accepts_common_forms() {
        assert_eq!(parse_version("1.1.3"), Some((1, 1, 3)));
        assert_eq!(parse_version("v1.1.3"), Some((1, 1, 3)));
        assert_eq!(parse_version(" V1.2.3 "), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("1"), Some((1, 0, 0)));
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("abc"), None);
    }

    #[test]
    fn prerelease_tags_are_ignored() {
        assert_eq!(parse_version("1.2.0-beta.1"), Some((1, 2, 0)));
        assert!(!is_newer("1.2.0-beta", "1.2.0"));
    }

    #[test]
    fn is_newer_compares_numerically() {
        assert!(is_newer("1.1.10", "1.1.9"));
        assert!(!is_newer("1.1.9", "1.1.10"));
        assert!(!is_newer("1.1.9", "1.1.9"));
        assert!(!is_newer("garbage", "1.1.9"));
    }

    const BASE: &str = "https://github.com/tt22yui/zokey/releases/download/v1.1.3";
    const REL_BASE: &str = "https://github.com/tt22yui/zokey/releases/latest/download";

    fn two_file_manifest() -> String {
        format!(
            r#"{{
              "version": "1.1.3",
              "notes": "修了个 bug",
              "files": [
                {{"name":"zokey.exe","url":"{BASE}/zokey.exe","sha256":"AA","size":10}},
                {{"name":"zokey_shell_ext.dll","url":"{BASE}/zokey_shell_ext.dll","sha256":"BB","size":5}}
              ]
            }}"#
        )
    }

    #[test]
    fn manifest_decides_update_and_sums_size() {
        let text = two_file_manifest();
        let found = parse_manifest(&text, "1.1.2", REL_BASE).unwrap().expect("应有更新");
        assert_eq!(found.version, "1.1.3");
        assert_eq!(found.notes, "修了个 bug");
        assert_eq!(found.size, 15);
        assert_eq!(found.payloads.len(), 2);
        assert_eq!(found.payloads[1].name, "zokey_shell_ext.dll");

        assert!(parse_manifest(&text, "1.1.3", REL_BASE).unwrap().is_none());
        assert!(parse_manifest(&text, "1.2.0", REL_BASE).unwrap().is_none(), "本地更新时不该降级");
    }

    #[test]
    fn single_file_manifest_still_works() {
        // 兼容 zgit 那套「清单里只有一个 url」的写法
        let text = format!(
            r#"{{"version":"1.1.3","url":"{BASE}/zokey.exe","sha256":"AA","size":10}}"#
        );
        let found = parse_manifest(&text, "1.1.2", REL_BASE).unwrap().unwrap();
        assert_eq!(found.payloads.len(), 1);
        assert_eq!(found.payloads[0].name, "zokey.exe");
    }

    #[test]
    fn relative_url_is_resolved_against_manifest_dir() {
        let text = r#"{"version":"1.1.3","files":[{"name":"zokey.exe","url":"zokey.exe","sha256":"AA"}]}"#;
        let found = parse_manifest(text, "1.1.2", "http://127.0.0.1:8080/updates/")
            .unwrap()
            .unwrap();
        assert_eq!(found.payloads[0].url, "http://127.0.0.1:8080/updates/zokey.exe");
    }

    #[test]
    fn https_manifest_rejects_http_payload() {
        let text = r#"{"version":"1.1.3","files":[{"name":"zokey.exe","url":"http://m/zokey.exe","sha256":"AA"}]}"#;
        let err = parse_manifest(text, "1.1.2", REL_BASE).unwrap_err();
        assert!(err.contains("https"), "应明确说清要 https：{err}");
    }

    #[test]
    fn local_http_base_still_allows_http_payload() {
        let text = r#"{"version":"1.1.3","files":[{"name":"zokey.exe","url":"http://127.0.0.1:8080/zokey.exe","sha256":"AA"}]}"#;
        assert!(parse_manifest(text, "1.1.2", "http://127.0.0.1:8080").unwrap().is_some());
    }

    #[test]
    fn unsafe_names_are_rejected() {
        for bad in ["../zokey.exe", "sub/zokey.exe", "sub\\zokey.exe", ".."] {
            // 反斜杠在 JSON 里要转义，否则先挂在解析上、测不到这条规则
            let json_name = bad.replace('\\', "\\\\");
            let text = format!(
                r#"{{"version":"1.1.3","files":[{{"name":"{json_name}","url":"a","sha256":"AA"}}]}}"#
            );
            let err = parse_manifest(&text, "1.1.2", REL_BASE).unwrap_err();
            assert!(err.contains("不安全"), "{bad} 应被拒绝：{err}");
        }
    }

    #[test]
    fn manifest_without_exe_is_rejected() {
        let text = r#"{"version":"1.1.3","files":[{"name":"zokey_shell_ext.dll","url":"a","sha256":"AA"}]}"#;
        let err = parse_manifest(text, "1.1.2", REL_BASE).unwrap_err();
        assert!(err.contains("没有 exe"), "actual: {err}");
    }

    #[test]
    fn missing_fields_are_rejected() {
        let base = REL_BASE;
        assert!(parse_manifest(r#"{"version":"1.1.3"}"#, "1.1.2", base).unwrap_err().contains("没有任何文件"));
        assert!(parse_manifest(
            r#"{"version":"1.1.3","files":[{"name":"a.exe","url":"","sha256":"AA"}]}"#,
            "1.1.2",
            base
        )
        .unwrap_err()
        .contains("缺少"));
        assert!(parse_manifest(r#"{"version":1.1}"#, "1.1.2", base).unwrap_err().contains("格式不对"));
    }

    #[test]
    fn staged_and_target_names_round_trip() {
        for (target, staged) in [
            ("zokey.exe", "zokey.new.exe"),
            ("zokey_shell_ext.dll", "zokey_shell_ext.new.dll"),
        ] {
            assert_eq!(
                staged_path(Path::new(target)).file_name().unwrap(),
                staged,
                "staged from {target}"
            );
            assert_eq!(target_name_of(Path::new(staged)), target, "target from {staged}");
        }
    }

    #[test]
    fn oversized_package_is_rejected_before_download() {
        let dir = scratch("oversize");
        let payload = Payload {
            name: "zokey.exe".into(),
            url: "http://127.0.0.1:1/zokey.exe".into(),
            sha256: "00".into(),
            size: MAX_PACKAGE_BYTES + 1,
        };
        let target = dir.join("zokey.new.exe");
        let err = download_to(&payload, &target, 0, 0, &mut |_| {}).unwrap_err();
        assert!(err.contains("过大"), "应提示体积超限：{err}");
        assert!(!target.exists(), "不该留下半成品");
        fs::remove_dir_all(&dir).unwrap();
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zokey-update-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 起一个只回一次的极简 HTTP 服务器，返回 `(url, join handle)`。
    ///
    /// 为什么要真起服务器：下载这一步的核心是「流式读 + 边读边算 sha」，用 `Vec<u8>` 直接
    /// 喂进去就测不到 `as_reader` 那层。用 `TcpListener` 而不是引测试框架，是为了不给
    /// dev-dependencies 再加一个 HTTP server。
    fn serve_once(status: u16, body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        use std::io::{BufRead, BufReader};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            // 读到空行 = 请求头结束，此时才回响应（不回的话客户端会一直等）
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if line == "\r\n" {
                    break;
                }
                line.clear();
            }
            let mut out = stream;
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = out.write_all(head.as_bytes());
            let _ = out.write_all(&body);
            let _ = out.flush();
        });
        (format!("http://{addr}"), handle)
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
    }

    fn payload_for(url: &str, body: &[u8], sha: &str) -> Payload {
        Payload {
            name: "zokey.exe".into(),
            url: url.to_string(),
            sha256: sha.to_string(),
            size: body.len() as u64,
        }
    }

    #[test]
    fn download_verifies_checksum_and_cleans_up_on_failure() {
        let dir = scratch("download");
        let body = b"fake-exe-bytes".to_vec();
        let target = dir.join("zokey.new.exe");

        let (url, handle) = serve_once(200, body.clone());
        let good = payload_for(&url, &body, &sha256_hex(&body));
        download_to(&good, &target, body.len() as u64, 0, &mut |_| {}).unwrap();
        handle.join().unwrap();
        assert_eq!(fs::read(&target).unwrap(), body, "内容要逐字节一致");

        // sha 不符：必须拒绝，而且不能留下半成品
        let (url, handle) = serve_once(200, body.clone());
        let bad = payload_for(&url, &body, &"0".repeat(64));
        let err = download_to(&bad, &target, body.len() as u64, 0, &mut |_| {}).unwrap_err();
        handle.join().unwrap();
        assert!(err.contains("校验失败"), "actual: {err}");
        assert!(!target.exists(), "被丢弃的载荷不该留在程序目录");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn download_reports_monotonic_progress() {
        let dir = scratch("progress");
        // 1.2MB 的假包：跨过好几个 PROGRESS_STEP，能验证「中间是否在报」
        let body: Vec<u8> = (0..1_200_000u32).map(|i| (i % 251) as u8).collect();
        let target = dir.join("zokey.new.exe");
        let total = body.len() as u64;

        let (url, handle) = serve_once(200, body.clone());
        let payload = payload_for(&url, &body, &sha256_hex(&body));

        let mut seen: Vec<u64> = Vec::new();
        download_to(&payload, &target, total, 0, &mut |p| seen.push(p.copied)).unwrap();
        handle.join().unwrap();

        assert_eq!(*seen.first().unwrap(), 0, "第一条必须是 0 字节");
        assert!(seen.windows(2).all(|w| w[0] <= w[1]), "进度必须单调不减: {seen:?}");
        assert!(seen.len() >= 3, "下载阶段事件太少: {seen:?}");
        assert_eq!(*seen.last().unwrap(), total, "最后一条应到满格");

        fs::remove_dir_all(&dir).unwrap();
    }
}
