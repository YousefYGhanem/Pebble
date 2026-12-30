// bundle once, render many stills: node stills.mjs <comp> <sec> [<sec>...]
import { bundle } from '@remotion/bundler'
import { renderStill, selectComposition } from '@remotion/renderer'
import path from 'node:path'
const [comp, ...secs] = process.argv.slice(2)
const serveUrl = await bundle({ entryPoint: path.resolve('src/index.ts') })
const composition = await selectComposition({ serveUrl, id: comp, inputProps: { id: comp } })
for (const s of secs) {
  const output = `out/review/${comp}-${s}s.png`
  await renderStill({ serveUrl, composition, frame: Math.round(Number(s) * 30), output, inputProps: { id: comp } })
  console.log(output)
}
