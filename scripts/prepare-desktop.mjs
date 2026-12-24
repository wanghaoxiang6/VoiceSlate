import { copyFileSync, mkdirSync } from 'node:fs'

// Windows 安装目录带上与构建环境一致的运行程序，仓库不保存二进制文件。
if (process.platform === 'win32') {
  mkdirSync('tools/node-runtime', { recursive: true })
  copyFileSync(process.execPath, 'tools/node-runtime/node.exe')
}
