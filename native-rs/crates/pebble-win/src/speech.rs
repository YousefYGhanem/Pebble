// Reading text aloud with Windows' own voices (native/Radios.cs Speech): `say` writes a WAV, `play`/`stop` let the
// island read it and stop reading.
use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use windows::core::{HSTRING, PCWSTR};

fn err(e: windows::core::Error) -> String { e.message() }

/// Speaks text into a WAV file. language: "en", "nl-NL"… uses the first voice of that language (else the default voice).
pub fn say(text: &str, language: &str, wav_path: &str) -> Result<(), String> {
    let synth = SpeechSynthesizer::new().map_err(err)?;
    if !language.is_empty() {
        let voices = SpeechSynthesizer::AllVoices().map_err(err)?;
        let lang = language.to_lowercase();
        if let Some(v) = voices.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string_lossy().to_lowercase().starts_with(&lang))) {
            synth.SetVoice(&v).map_err(err)?;
        }
    }
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text)).and_then(|op| op.join()).map_err(err)?;
    let size = stream.Size().map_err(err)? as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).map_err(err)?).map_err(err)?;
    reader.LoadAsync(size).and_then(|op| op.join()).map_err(err)?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).map_err(err)?;
    if let Some(dir) = std::path::Path::new(wav_path).parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(wav_path, bytes).map_err(|e| e.to_string())
}

/// Starts playing a WAV in the background (replacing anything this was playing).
pub fn play(wav_path: &str) -> Result<(), String> {
    let w: Vec<u16> = wav_path.encode_utf16().chain([0]).collect();
    if unsafe { PlaySoundW(PCWSTR(w.as_ptr()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) }.as_bool() { Ok(()) } else { Err("could not play that sound".into()) }
}

/// Stops what play started.
pub fn stop() { unsafe { let _ = PlaySoundW(PCWSTR::null(), None, SND_ASYNC); } }

#[cfg(test)]
mod tests {
    #[test]
    fn say_writes_a_wav() {
        let f = std::env::temp_dir().join("pebble-win-say.wav");
        super::say("Hello", "en", f.to_str().unwrap()).unwrap();
        let b = std::fs::read(&f).unwrap();
        assert!(b.len() > 1000 && &b[..4] == b"RIFF");
        let _ = std::fs::remove_file(f);
    }
}
