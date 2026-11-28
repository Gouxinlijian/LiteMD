//! 检查更新：
//! 桌面端走 tauri-plugin-updater（应用内下载并静默安装，安装完成后重启）；
//! 安卓端官方 updater 不支持，由前端请求 GitHub Releases 比对版本后打开下载页，
//! 这里只提供跨平台的「用系统浏览器打开链接」能力。

#[cfg(not(target_os = "android"))]
use serde::Serialize;

/// 可用更新信息（返回给前端展示）
#[cfg(not(target_os = "android"))]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// 检查是否有新版本（仅桌面）：按 tauri.conf.json 的 endpoints 拉取 latest.json 比对版本
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<Option<UpdateInfo>, String> {
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("更新组件初始化失败：{e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("检查更新失败：{e}"))?;

    Ok(update.map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| d.to_string()),
    }))
}

/// 下载并安装更新（仅桌面）：下载进度通过 update-progress 事件推给前端。
/// Windows 下安装器接管后会由 updater 退出并重启应用；其他桌面平台在此处主动重启
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Emitter;
    use tauri_plugin_updater::UpdaterExt;

    let updater = app
        .updater()
        .map_err(|e| format!("更新组件初始化失败：{e}"))?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("检查更新失败：{e}"))?
        .ok_or_else(|| "当前已是最新版本".to_string())?;

    let emitter = app.clone();
    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            move |chunk_length, content_length| {
                downloaded += chunk_length as u64;
                let _ = emitter.emit(
                    "update-progress",
                    serde_json::json!({
                        "downloaded": downloaded,
                        "total": content_length,
                    }),
                );
            },
            || {},
        )
        .await
        .map_err(|e| format!("下载或安装更新失败：{e}"))?;

    // Windows：上面已由 updater 退出应用，不会执行到这里；
    // 其他桌面平台：安装完成，重启以加载新版本
    app.restart()
}

/// 用系统默认浏览器打开链接（桌面 ShellExecuteW / 安卓 ACTION_VIEW）
#[tauri::command]
pub fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("仅支持 http/https 链接".to_string());
    }

    #[cfg(target_os = "android")]
    {
        crate::file_opener::call(&app, "openUrl", serde_json::json!({ "url": url }))?;
        return Ok(());
    }

    #[cfg(windows)]
    {
        let _ = app;
        let operation = to_wide("open");
        let target = to_wide(&url);
        let result = unsafe {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                std::ptr::null_mut(), // hwnd：无父窗口
                operation.as_ptr(),   // operation：open
                target.as_ptr(),      // URL
                std::ptr::null(),     // 参数
                std::ptr::null(),     // 工作目录：继承当前
                1,                    // SW_SHOWNORMAL
            )
        };
        // ShellExecute 返回值 ≤32 表示失败
        if (result as isize) > 32 {
            Ok(())
        } else {
            Err(format!("打开链接失败，错误码：{}", result as isize))
        }
    }

    #[cfg(not(any(target_os = "android", windows)))]
    {
        let _ = (app, url);
        Err("当前平台不支持打开链接".to_string())
    }
}

/// 转 UTF-16 空终止字符串，供 ShellExecuteW 使用（仅 Windows）
#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
