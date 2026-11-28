// 收集打包产物到项目根目录 release/。
// Tauri 没有「输出目录」配置项，NSIS 安装包固定落在 src-tauri/target/release/bundle/nsis/，
// 所以构建完成后由本脚本搬到 release/（交付约定：安装包统一放 release/，每次替换旧包、不留历史版本）。
// 检查更新依赖 latest.json：这里按安装包与 .sig 一并生成，发布时三个文件一起上传。
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const nsisDir = join(root, 'src-tauri', 'target', 'release', 'bundle', 'nsis')
const outDir = join(root, 'release')
/** 对外交付的固定文件名（与 LiteMD-android-arm64.apk 命名风格一致） */
const outName = 'LiteMD-win-x64-setup.exe'
/** 更新检查用的固定地址（tag 必须为 vX.Y.Z，与 tauri.conf.json 的 version 一致） */
const RELEASE_BASE = 'https://github.com/Gouxinlijian/LiteMD/releases/download'

if (!existsSync(nsisDir)) {
  console.error(`未找到 NSIS 产物目录：${nsisDir}\n请先执行 npm run build:win`)
  process.exit(1)
}

// 取最新的安装包：target 里可能残留上一次构建的旧版本
const installers = readdirSync(nsisDir)
  .filter((f) => f.toLowerCase().endsWith('.exe'))
  .map((f) => ({ name: f, mtime: statSync(join(nsisDir, f)).mtimeMs }))
  .sort((a, b) => b.mtime - a.mtime)

if (installers.length === 0) {
  console.error(`NSIS 目录下没有 .exe 安装包：${nsisDir}`)
  process.exit(1)
}

const src = join(nsisDir, installers[0].name)
const sigSrc = `${src}.sig`
if (!existsSync(sigSrc)) {
  console.error(
    `未找到更新签名文件：${sigSrc}\n` +
      'Tauri 需要 TAURI_SIGNING_PRIVATE_KEY（可选 TAURI_SIGNING_PRIVATE_KEY_PASSWORD）才能生成 .sig，\n' +
      '请按 README「检查更新与发布」配置私钥后重新执行 npm run build:win。',
  )
  process.exit(1)
}

mkdirSync(outDir, { recursive: true })

// 每次替换旧包：先清掉 release/ 里的 Windows 安装包与更新清单（APK 等其他产物不动）
let replaced = 0
for (const f of readdirSync(outDir)) {
  const lower = f.toLowerCase()
  if (lower.endsWith('.exe') || lower.endsWith('.exe.sig') || lower === 'latest.json') {
    rmSync(join(outDir, f))
    replaced++
  }
}

const dst = join(outDir, outName)
copyFileSync(src, dst)
copyFileSync(sigSrc, `${dst}.sig`)

// 生成 updater 端点所需的 latest.json（versions/tag 来自 tauri.conf.json）
const conf = JSON.parse(readFileSync(join(root, 'src-tauri', 'tauri.conf.json'), 'utf8'))
const version = conf.version
const latest = {
  version,
  notes: process.env.UPDATE_NOTES || '',
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: readFileSync(`${dst}.sig`, 'utf8').trim(),
      url: `${RELEASE_BASE}/v${version}/${outName}`,
    },
  },
}
writeFileSync(join(outDir, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`)

const size = (statSync(dst).size / 1024 / 1024).toFixed(2)
console.log(`已收集 ${installers[0].name} → release/${outName}（${size} MB${replaced ? `，替换旧文件 ${replaced} 个` : ''}）`)
console.log(`已生成 release/latest.json（v${version}），发布时需与 ${outName}、${outName}.sig 一起上传到 tag v${version}`)
