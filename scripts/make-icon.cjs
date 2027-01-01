// `npm run icon`: draws Pebble's icons (scripts/pearl-icon.html), each size drawn for that size (16-32 px get bigger
// eyes and a thinner setting), and writes for every icon you can choose in Settings (lavender, cream, graphite):
//   build/icons/<name>.png                    its picture in Settings
//   build/icons/<name>.ico, <name>-tray.ico   the windows' and the tray's icon
// and from lavender, the one the exe and installer carry:
//   build/icon.png, build/icon.ico, extensions/chat/icon-*.png
// and the Microsoft Store package's logos: build/appx/*.png (Pip in the middle of each, on a transparent tile)
// `npm run icon -- native <folder>` writes Pebble Native's set (copper, blackpearl, graphite) there instead.
const { app, BrowserWindow } = require('electron')
const fs = require('node:fs')
const path = require('node:path')

app.commandLine.appendSwitch('enable-unsafe-swiftshader') // WebGL also where there is no graphics card

const root = path.join(__dirname, '..'), dir = path.join(root, 'build', 'icons')
const SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256], TRAY = [16, 20, 24, 32, 40, 48]

/** PNG images → one .ico (PNG entries: Windows Vista and later). */
function ico(pngs) {
  const head = Buffer.alloc(6 + 16 * pngs.length)
  head.writeUInt16LE(1, 2) // type: icon
  head.writeUInt16LE(pngs.length, 4)
  let offset = head.length
  pngs.forEach(({ size, data }, i) => {
    const e = 6 + 16 * i
    head.writeUInt8(size >= 256 ? 0 : size, e) // 0 means 256
    head.writeUInt8(size >= 256 ? 0 : size, e + 1)
    head.writeUInt16LE(1, e + 4) // planes
    head.writeUInt16LE(32, e + 6) // bits per pixel
    head.writeUInt32LE(data.length, e + 8)
    head.writeUInt32LE(offset, e + 12)
    offset += data.length
  })
  return Buffer.concat([head, ...pngs.map(p => p.data)])
}

/** The Store's tile and taskbar logos: [file, width, height, Pip's size]. */
const STORE = [['StoreLogo.png', 50, 50, 50], ['Square44x44Logo.png', 44, 44, 44], ['Square150x150Logo.png', 150, 150, 96],
  ['Wide310x150Logo.png', 310, 150, 96], ['LargeTile.png', 310, 310, 190], ['SmallTile.png', 71, 71, 48], ['SplashScreen.png', 620, 300, 160]]

app.whenReady().then(async () => {
  const win = new BrowserWindow({ show: false })
  await win.loadFile(path.join(__dirname, 'pearl-icon.html'), { hash: 'quiet' })
  /** a PNG: the icon at `size`, in the middle of a w x h transparent picture */
  const png = async (name, size, w = size, h = size) => Buffer.from(await win.webContents.executeJavaScript(`(() => {
    const c = document.createElement('canvas'); c.width = ${w}; c.height = ${h}
    c.getContext('2d').drawImage(icon('${name}', ${size}), ${Math.round((w - size) / 2)}, ${Math.round((h - size) / 2)})
    return c.toDataURL('image/png').split(',')[1] })()`), 'base64')
  const write = async (name, out) => {
    const made = []
    for (const size of SIZES) made.push({ size, data: await png(name, size) })
    fs.writeFileSync(path.join(out, `${name}.ico`), ico(made))
    fs.writeFileSync(path.join(out, `${name}-tray.ico`), ico(made.filter(m => TRAY.includes(m.size))))
    fs.writeFileSync(path.join(out, `${name}.png`), await png(name, 128))
  }
  const at = process.argv.indexOf('native')
  if (at > 0) for (const name of ['copper', 'blackpearl', 'graphite']) await write(name, path.resolve(process.argv[at + 1]))
  else {
    for (const name of ['lavender', 'cream', 'graphite']) await write(name, dir)
    fs.writeFileSync(path.join(root, 'build', 'icon.png'), await png('lavender', 256))
    fs.copyFileSync(path.join(dir, 'lavender.ico'), path.join(root, 'build', 'icon.ico'))
    for (const size of [16, 48, 128]) fs.writeFileSync(path.join(root, 'extensions', 'chat', `icon-${size}.png`), await png('lavender', size))
    for (const [file, w, h, size] of STORE) fs.writeFileSync(path.join(root, 'build', 'appx', file), await png('lavender', size, w, h))
  }
  app.quit()
}).catch(e => { console.error(e); app.exit(1) })
