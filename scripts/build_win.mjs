// Windows 打包入口：读取本机签名配置 → tauri build → 收集产物并生成 latest.json。
// 签名配置放项目根 signing.env.json（不入库），这里负责把私钥与密码注入环境变量，
// 避免每次手动设置 TAURI_SIGNING_PRIVATE_KEY / TAURI_SIGNING_PRIVATE_KEY_PASSWORD。
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const envFile = join(root, 'signing.env.json')

if (!existsSync(envFile)) {
  console.error(
    `未找到签名配置：${envFile}\n` +
      '请创建该文件（不要提交到仓库）：\n' +
      '{\n  "privateKeyPath": "%USERPROFILE%\\\\.tauri\\\\litemd.key",\n  "password": "<私钥密码>"\n}',
  )
  process.exit(1)
}

const config = JSON.parse(readFileSync(envFile, 'utf8'))
const keyPath = String(config.privateKeyPath || '').replace(/%([^%]+)%/g, (_, name) => process.env[name] || '')

if (!keyPath || !existsSync(keyPath)) {
  console.error(`私钥文件不存在：${keyPath}\n请确认 signing.env.json 的 privateKeyPath，或重新生成密钥`)
  process.exit(1)
}

const env = {
  ...process.env,
  TAURI_SIGNING_PRIVATE_KEY: readFileSync(keyPath, 'utf8'),
  TAURI_SIGNING_PRIVATE_KEY_PASSWORD: String(config.password ?? ''),
}

function run(cmd, args) {
  const result = spawnSync(cmd, args, { cwd: root, env, stdio: 'inherit' })
  if (result.error) {
    console.error(`执行失败：${cmd} ${args.join(' ')}\n${result.error.message}`)
    process.exit(1)
  }
  if (result.status !== 0) process.exit(result.status ?? 1)
}

// 直接调用本地 CLI 入口，避免 shell 拼接（Windows 上 npx.cmd 需要 shell，会触发 DEP0190）
run(process.execPath, [join(root, 'node_modules', '@tauri-apps', 'cli', 'tauri.js'), 'build'])
run(process.execPath, [join(root, 'scripts', 'collect_release.mjs')])
