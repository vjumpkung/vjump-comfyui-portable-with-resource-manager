// Build only. Launching the manager would select a real install unless explicitly overridden.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const cwd = fileURLToPath(new URL('../', import.meta.url))
const args = process.argv.slice(2)
if (args.length && (args.length !== 1 || args[0] !== '--release')) {
  throw new Error('Usage: node scripts/build-gpui.mjs [--release]')
}
const release = args.length === 1
const options = { cwd, windowsHide: true, stdio: 'inherit' }
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--no-deps', '--format-version=1'], { cwd, encoding: 'utf8' }))
const pkg = metadata.packages.find(p => p.name === 'desktop-gpui')
const binary = pkg.targets.find(t => t.kind.includes('bin')).name
if (!binary.endsWith('-gpui')) throw new Error('Missing GPUI test suffix')
execFileSync('pnpm', ['-C', 'ui', 'build:viewer'], { ...options, shell: process.platform === 'win32' })
execFileSync('cargo', ['build', '--locked', '-p', pkg.name, '--bin', binary, ...args], options)
const out = path.join(metadata.target_directory, release ? 'release' : 'debug')
const ext = process.platform === 'win32' ? '.exe' : ''
const artifacts = path.join(out, 'artifacts')
mkdirSync(artifacts, { recursive: true })
const artifact = path.join(artifacts, `${binary}_${pkg.version}-gpui_${process.arch}${ext}`)
copyFileSync(path.join(out, binary + ext), artifact)
console.log(artifact)
