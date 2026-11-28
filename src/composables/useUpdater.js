import { invoke } from '@tauri-apps/api/core'
import { getVersion } from '@tauri-apps/api/app'
import { listen } from '@tauri-apps/api/event'
import { useAppStore } from '../stores/app'
import { useI18n } from '../utils/i18n'
import { isAndroid } from '../utils/platform'

/** GitHub 仓库：安卓端用它比对版本，桌面端由 Rust updater 读 latest.json */
const RELEASES_API = 'https://api.github.com/repos/Gouxinlijian/LiteMD/releases/latest'
const RELEASES_PAGE = 'https://github.com/Gouxinlijian/LiteMD/releases/latest'
/** 安卓安装包直链：点「去下载」直接开始下载，省掉在 Releases 页里找包 */
const ANDROID_APK_URL = `${RELEASES_PAGE}/download/LiteMD-android-arm64.apk`
/** 自动检查间隔：24 小时内只检查、只提示一次 */
const CHECK_INTERVAL = 24 * 60 * 60

/** 事件监听只注册一次（模块级） */
let progressUnlisten = null
let initialized = false

/** 去掉 v 前缀，按数字逐段比较，返回 1 / 0 / -1 */
function compareVersion(a, b) {
  const parse = (v) =>
    String(v || '')
      .replace(/^v/i, '')
      .split('.')
      .map((n) => parseInt(n, 10) || 0)
  const pa = parse(a)
  const pb = parse(b)
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const diff = (pa[i] || 0) - (pb[i] || 0)
    if (diff) return diff > 0 ? 1 : -1
  }
  return 0
}

/**
 * 检查更新：
 * - 桌面：Rust 侧 tauri-plugin-updater 请求 latest.json 并比对版本，可应用内下载安装
 * - 安卓：官方 updater 不支持，直接请求 GitHub Releases API 比对 tag，提示后跳下载页
 */
export function useUpdater() {
  const store = useAppStore()
  const { t } = useI18n()

  /** 启动时初始化：读版本号 + 注册下载进度监听（桌面） */
  async function initUpdater() {
    if (initialized) return
    initialized = true
    try {
      store.appVersion = await getVersion()
    } catch {
      store.appVersion = ''
    }
    if (isAndroid || progressUnlisten) return
    progressUnlisten = await listen('update-progress', (e) => {
      const { downloaded, total } = e.payload || {}
      if (total) {
        store.updateProgress = Math.min(100, Math.round((downloaded / total) * 100))
      }
    })
  }

  async function savePrefs() {
    if (store.preferences) await invoke('save_preferences', { prefs: store.preferences })
  }

  /** 安卓：GitHub Releases API 比对 tag；无更新返回 null */
  async function checkOnAndroid() {
    // 版本号读取失败时不比对，避免把任何 tag 都误判为更新
    if (!store.appVersion) return null
    const res = await fetch(RELEASES_API, {
      headers: { Accept: 'application/vnd.github+json' },
    })
    if (!res.ok) throw new Error(`HTTP ${res.status}`)
    const data = await res.json()
    const tag = data.tag_name || data.name || ''
    if (!tag || compareVersion(tag, store.appVersion) <= 0) return null
    // 该 Release 必须真的带了 APK 才提示，避免下载链接 404
    const apk = Array.isArray(data.assets)
      ? data.assets.find((a) => a.name === 'LiteMD-android-arm64.apk')
      : null
    if (!apk) return null
    return {
      version: String(tag).replace(/^v/i, ''),
      notes: data.body || '',
      date: data.published_at || '',
      url: apk.browser_download_url || ANDROID_APK_URL,
    }
  }

  /** 桌面：Rust updater 返回 null 表示已是最新 */
  async function checkOnDesktop() {
    const info = await invoke('check_update')
    if (!info) return null
    return {
      version: info.version,
      notes: info.notes || '',
      date: info.date || '',
      url: RELEASES_PAGE,
    }
  }

  /**
   * 检查更新。
   * silent=true 为启动时自动检查：24 小时内不重复请求，失败不打扰，同版本 24 小时内不重复弹窗。
   */
  async function checkForUpdate({ silent = false } = {}) {
    const prefs = store.preferences
    if (!prefs || store.updateStatus === 'checking' || store.updateStatus === 'downloading') return

    const now = Math.floor(Date.now() / 1000)
    if (silent && now - (prefs.lastUpdateCheckAt || 0) < CHECK_INTERVAL) return

    store.updateStatus = 'checking'
    store.updateError = ''
    store.updateNotice = silent ? '' : t('updateChecking')

    let info = null
    try {
      info = isAndroid ? await checkOnAndroid() : await checkOnDesktop()
    } catch (e) {
      store.updateStatus = 'error'
      store.updateError = String(e)
      // 自动检查失败静默；手动检查给出原因
      if (!silent) store.updateNotice = `${t('updateFailed')}：${store.updateError}`
      else store.updateNotice = ''
    }

    // 失败也记录时间：避免离线时每次启动都发请求
    if (prefs) {
      prefs.lastUpdateCheckAt = now
      await savePrefs()
    }

    if (store.updateStatus === 'error') return

    store.updateStatus = 'idle'
    if (!info) {
      store.updateInfo = null
      store.updateNotice = silent ? '' : t('updateLatest')
      return
    }

    store.updateInfo = info
    store.updateNotice = `${t('updateAvailable')} v${info.version}`

    // 同版本 24 小时内已提示过就不再自动弹窗，手动检查仍然弹
    const sameVersion = prefs?.lastPromptedVersion === info.version
    const recentPrompt = now - (prefs?.lastPromptedAt || 0) < CHECK_INTERVAL
    if (!silent || !(sameVersion && recentPrompt)) {
      store.updateDialogOpen = true
      if (prefs) {
        prefs.lastPromptedVersion = info.version
        prefs.lastPromptedAt = now
        await savePrefs()
      }
    }
  }

  /** 立即更新：桌面应用内下载安装并重启；安卓打开下载页手动安装 */
  async function installUpdate() {
    if (store.updateStatus === 'downloading') return
    const url = store.updateInfo?.url || RELEASES_PAGE

    if (isAndroid) {
      try {
        await invoke('open_url', { url })
        store.updateDialogOpen = false
      } catch (e) {
        store.updateStatus = 'error'
        store.updateError = String(e)
      }
      return
    }

    store.updateStatus = 'downloading'
    store.updateProgress = 0
    store.updateError = ''
    try {
      // 安装成功后应用自动重启，正常不会返回
      await invoke('install_update')
    } catch (e) {
      store.updateStatus = 'error'
      store.updateError = String(e)
    }
  }

  function closeUpdateDialog() {
    store.updateDialogOpen = false
    if (store.updateStatus === 'downloading') return
    store.updateStatus = 'idle'
    store.updateError = ''
  }

  return { initUpdater, checkForUpdate, installUpdate, closeUpdateDialog }
}
