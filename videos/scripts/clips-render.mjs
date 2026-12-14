// the Reddit clips: render every clip (or the ones named) to out/<clip>/v<N>.mp4, keeping earlier versions
import { bundle } from '@remotion/bundler'
import { renderMedia, selectComposition } from '@remotion/renderer'
import fs from 'node:fs'
import path from 'node:path'
const ids = process.argv.slice(2).length ? process.argv.slice(2) : ['claude', 'codex', 'windows', 'overview']
const serveUrl = await bundle({ entryPoint: path.resolve('src/index.ts') })
for (const id of ids) {
  const dir = `out/${id}`; fs.mkdirSync(dir, { recursive: true })
  const v = fs.readdirSync(dir).filter(f => /^v\d+\.mp4$/.test(f)).length + 1
  const composition = await selectComposition({ serveUrl, id, inputProps: { id } })
  const outputLocation = `${dir}/v${v}.mp4`
  await renderMedia({ serveUrl, composition, codec: 'h264', crf: 16, outputLocation, inputProps: { id }, muted: true })
  console.log(outputLocation, (fs.statSync(outputLocation).size / 1e6).toFixed(1) + ' MB')
}
