// The Microsoft Store's trailers (docs/store/trailer-en.mp4, trailer-ar.mp4: 1920 x 1080, 60 fps, BT.709, AAC), each one's
// thumbnail, and the page's hero art. Run in videos/: node scripts/store-trailers.mjs   (ffmpeg comes through uv)
import { bundle } from '@remotion/bundler'
import { renderMedia, renderStill, selectComposition } from '@remotion/renderer'
import { execFileSync } from 'node:child_process'
import path from 'node:path'
const ffmpeg = execFileSync('uv', ['run', '-q', '--with', 'imageio-ffmpeg', 'python', '-c', 'import imageio_ffmpeg as i; print(i.get_ffmpeg_exe())'], { encoding: 'utf8' }).trim()
const serveUrl = await bundle({ entryPoint: path.resolve('src/index.ts') })
const store = '../docs/store'
const hero = await selectComposition({ serveUrl, id: 'Hero' })
await renderStill({ serveUrl, composition: hero, output: `${store}/hero.png` })
for (const lang of ['en', 'ar']) {
  const inputProps = { lang, fps: 60, wide: true }
  const composition = await selectComposition({ serveUrl, id: `Launch-${lang}-wide`, inputProps })
  await renderStill({ serveUrl, composition, inputProps, frame: 175 * 2, output: `${store}/trailer-${lang}.png` }) // the question card
  const master = `out/wide/master-${lang}.mp4`
  await renderMedia({ serveUrl, composition, inputProps, codec: 'h264', crf: 8, audioCodec: 'aac', audioBitrate: '384k', outputLocation: master })
  // browsers and the Store expect limited range BT.709; Remotion's file says full range, BT.601
  execFileSync(ffmpeg, ['-v', 'error', '-y', '-i', master, '-vf', 'scale=in_range=pc:out_range=tv:in_color_matrix=bt601:out_color_matrix=bt709,format=yuv420p',
    '-c:v', 'libx264', '-profile:v', 'high', '-preset', 'slow', '-crf', '17', '-bf', '2', '-g', '30', '-flags', '+cgop',
    '-color_primaries', 'bt709', '-color_trc', 'bt709', '-colorspace', 'bt709', '-color_range', 'tv', '-af', 'loudnorm=I=-16:TP=-1.5:LRA=11', '-c:a', 'aac', '-b:a', '384k', '-ar', '48000', '-movflags', '+faststart', `${store}/trailer-${lang}.mp4`])
  console.log(`trailer-${lang} done`)
}
