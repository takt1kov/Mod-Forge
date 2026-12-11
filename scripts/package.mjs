import { spawnSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync } from 'node:fs'
import { resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const npm = process.platform === 'win32' ? 'npm.cmd' : 'npm'

const build = spawnSync(
  npm,
  ['run', 'tauri', '--prefix', 'apps/desktop', '--', 'build', '--no-bundle'],
  { cwd: root, stdio: 'inherit', shell: process.platform === 'win32' },
)
if (build.status !== 0) {
  process.exit(build.status ?? 1)
}

const exeName = process.platform === 'win32' ? 'hoi4-modforge.exe' : 'hoi4-modforge'
const exeSrc = resolve(root, 'apps/desktop/src-tauri/target/release', exeName)
if (!existsSync(exeSrc)) {
  console.error('Build finished but executable was not found:', exeSrc)
  process.exit(1)
}

const outDir = resolve(root, 'release')
mkdirSync(outDir, { recursive: true })
const exeDest = resolve(outDir, process.platform === 'win32' ? 'HOI4-ModForge.exe' : 'HOI4-ModForge')
cpSync(exeSrc, exeDest)
console.log('Portable build ready:', exeDest)
