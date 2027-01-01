import { Composition } from 'remotion'
import { Launch, type LaunchProps } from './launch/Launch'
import { DURATION } from './launch/cues'
import { Hero } from './launch/Hero'
import { Clip, clipDuration } from './Clip'
import { CLIPS } from './clips'

// One composition per language. fps is a prop: 30 for drafts and stills, 60 for the final (calculateMetadata).
export function Root() {
  return (
    <>
      {(['en', 'ar'] as const).flatMap(lang => [false, true].map(wide => (
        <Composition
          key={`${lang}${wide}`}
          id={`Launch-${lang}${wide ? '-wide' : ''}`}
          component={Launch}
          width={wide ? 1920 : 1080}
          height={wide ? 1080 : 1350}
          fps={30}
          durationInFrames={Math.round(DURATION * 30)}
          defaultProps={{ lang, fps: 30, wide } satisfies LaunchProps}
          calculateMetadata={({ props }) => ({ fps: props.fps, durationInFrames: Math.round(DURATION * props.fps) })}
        />
      )))}
      <Composition id="Hero" component={Hero} width={1920} height={1080} fps={30} durationInFrames={1} />
      {/* the Reddit clips (16:9, 30 fps, silent): see clips.ts */}
      {CLIPS.map(c => (
        <Composition key={c.id} id={c.id} component={Clip} defaultProps={{ id: c.id }} width={1920} height={1080} fps={30} durationInFrames={Math.round(clipDuration(c) * 30)} />
      ))}
    </>
  )
}
