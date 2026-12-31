use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use flate2::read::GzDecoder;

use crate::ai_packs::{AiPackId, AiPackRegistry};
use crate::error::WorkerError;
use crate::runner::JobOutcome;
use crate::save::unique_sibling_path;
use crate::undo::{UndoEntry, UndoStore};

/// Maximum live dictation duration (120 seconds at 16 kHz mono s16le = ~3.84 MB).
pub const MAX_DICTATION_SECS: usize = 120;
const MAX_DICTATION_BYTES: usize = (tinyasr::SAMPLE_RATE as usize) * 2 * MAX_DICTATION_SECS;

/// Output mode for offline audio/video transcription.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TranscribeOutputMode {
    /// Copy clean punctuated transcript text to clipboard.
    #[default]
    CopyText,
    /// Save non-destructive `<stem>_transcript.txt` sibling.
    TxtFile,
    /// Save non-destructive `<stem>.srt` subtitles with word timestamps.
    SrtFile,
}

/// A recognized word with start/end timestamps in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptWord {
    pub text: String,
    pub start: f32,
    pub end: f32,
    pub join: bool,
}

impl From<tinyasr::Word> for TranscriptWord {
    fn from(w: tinyasr::Word) -> Self {
        Self {
            text: w.text,
            start: w.start,
            end: w.end,
            join: w.join,
        }
    }
}

/// Formats seconds into an SRT timestamp (`HH:MM:SS,mmm`), clamping negative or non-finite values to 0.
pub fn format_srt_timestamp(secs: f32) -> String {
    let clamped = if secs.is_finite() && secs > 0.0 {
        f64::from(secs)
    } else {
        0.0
    };
    let total_ms = (clamped * 1000.0).round() as u64;
    let ms = total_ms % 1000;
    let total_secs = total_ms / 1000;
    let s = total_secs % 60;
    let total_mins = total_secs / 60;
    let m = total_mins % 60;
    let h = total_mins / 60;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

/// Joins recognized words into clean, readable punctuated text, respecting `word.join`.
pub fn join_transcript_words(words: &[TranscriptWord]) -> String {
    let mut out = String::new();
    for w in words {
        let piece = w.text.trim();
        if piece.is_empty() {
            continue;
        }
        if !out.is_empty() && !w.join {
            out.push(' ');
        }
        out.push_str(piece);
    }
    out
}

/// Formats word-level timestamps into a standard SubRip (`.srt`) subtitle file.
///
/// Groups words into readable cues (up to ~42 chars or 8 words, breaking early on sentence-ending
/// punctuation or pauses > 0.75s).
pub fn format_srt_subtitles(words: &[TranscriptWord]) -> String {
    const MAX_CUE_CHARS: usize = 42;
    const MAX_CUE_WORDS: usize = 8;
    const PAUSE_BREAK_SECS: f32 = 0.75;

    let mut cues: Vec<(f32, f32, String)> = Vec::new();
    let mut cur_start: Option<f32> = None;
    let mut cur_end: f32 = 0.0;
    let mut cur_text = String::new();
    let mut cur_words: usize = 0;

    let flush = |cues: &mut Vec<(f32, f32, String)>,
                 cur_start: &mut Option<f32>,
                 cur_end: f32,
                 cur_text: &mut String,
                 cur_words: &mut usize| {
        if let Some(start) = cur_start.take() {
            let trimmed = cur_text.trim();
            if !trimmed.is_empty() {
                let end = cur_end.max(start + 0.15);
                cues.push((start, end, trimmed.to_owned()));
            }
            cur_text.clear();
            *cur_words = 0;
        }
    };

    for w in words {
        let piece = w.text.trim();
        if piece.is_empty() {
            continue;
        }

        let pause_exceeded = cur_start.is_some() && (w.start - cur_end) > PAUSE_BREAK_SECS;
        let projected_len =
            cur_text.len() + usize::from(!cur_text.is_empty() && !w.join) + piece.len();
        let size_exceeded =
            cur_words >= MAX_CUE_WORDS || (!cur_text.is_empty() && projected_len > MAX_CUE_CHARS);

        if pause_exceeded || size_exceeded {
            flush(
                &mut cues,
                &mut cur_start,
                cur_end,
                &mut cur_text,
                &mut cur_words,
            );
        }

        if cur_start.is_none() {
            cur_start = Some(w.start.max(0.0));
        }
        if !cur_text.is_empty() && !w.join {
            cur_text.push(' ');
        }
        cur_text.push_str(piece);
        cur_end = w.end.max(w.start);
        cur_words += 1;

        if piece.ends_with(['.', '?', '!']) {
            flush(
                &mut cues,
                &mut cur_start,
                cur_end,
                &mut cur_text,
                &mut cur_words,
            );
        }
    }

    flush(
        &mut cues,
        &mut cur_start,
        cur_end,
        &mut cur_text,
        &mut cur_words,
    );

    let mut srt = String::new();
    for (idx, (start, end, text)) in cues.iter().enumerate() {
        if idx > 0 {
            srt.push('\n');
        }
        srt.push_str(&format!(
            "{}\n{} --> {}\n{}\n",
            idx + 1,
            format_srt_timestamp(*start),
            format_srt_timestamp(*end),
            text
        ));
    }
    srt
}

/// Converts raw little-endian 16-bit signed PCM bytes into mono `f32` samples in `[-1.0, 1.0]`.
pub fn pcm_i16_le_to_f32(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<2>();
    let mut out = Vec::with_capacity(chunks.len());
    for &chunk in chunks {
        let sample = i16::from_le_bytes(chunk);
        out.push(f32::from(sample) / 32768.0);
    }
    out
}

/// Converts raw little-endian 32-bit float PCM bytes into `f32` samples clamped to `[-1.0, 1.0]`.
pub fn pcm_f32_le_to_f32(bytes: &[u8]) -> Vec<f32> {
    let (chunks, _) = bytes.as_chunks::<4>();
    let mut out = Vec::with_capacity(chunks.len());
    for &chunk in chunks {
        let sample = f32::from_le_bytes(chunk);
        out.push(if sample.is_finite() {
            sample.clamp(-1.0, 1.0)
        } else {
            0.0
        });
    }
    out
}

/// Decodes any audio or video file to 16 kHz mono `f32` PCM via FFmpeg (`pipe:1`).
pub fn extract_audio_pcm_f32(ffmpeg_bin: &Path, input: &Path) -> Result<Vec<f32>, WorkerError> {
    if !input.is_file() {
        return Err(WorkerError::InvalidInput(format!(
            "source media file does not exist: {}",
            input.display()
        )));
    }

    let output = match Command::new(ffmpeg_bin)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(input)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "pipe:1"])
        .output()
    {
        Ok(out) => out,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(WorkerError::CommandFailed {
                cmd: ffmpeg_bin.display().to_string(),
                status: None,
                stderr: format!(
                    "`{}` binary not found on PATH; install ffmpeg to transcribe audio/video files",
                    ffmpeg_bin.display()
                ),
            });
        }
        Err(err) => return Err(WorkerError::Io(err)),
    };

    if !output.status.success() {
        return Err(WorkerError::CommandFailed {
            cmd: ffmpeg_bin.display().to_string(),
            status: output.status.code(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }

    Ok(pcm_f32_le_to_f32(&output.stdout))
}

fn is_gzip_file(path: &Path) -> Result<bool, WorkerError> {
    let mut file = File::open(path)?;
    let mut magic = [0u8; 2];
    let n = file.read(&mut magic)?;
    Ok(n == 2 && magic == [0x1f, 0x8b])
}

fn read_maybe_gzipped(path: &Path) -> Result<Vec<u8>, WorkerError> {
    if is_gzip_file(path)? {
        let file = File::open(path)?;
        let mut decoder = GzDecoder::new(file);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        Ok(out)
    } else {
        Ok(fs::read(path)?)
    }
}

/// Loads TinyASR `.tzf` + Silero VAD `.onnx` models, transparently supporting both
/// uncompressed files (via low-RAM streaming `Models::load_file`) and `.gz` files.
pub fn load_tinyasr_models(
    asr_path: &Path,
    vad_path: &Path,
) -> Result<tinyasr::Models, WorkerError> {
    let mut models = if !is_gzip_file(asr_path)? && !is_gzip_file(vad_path)? {
        tinyasr::Models::load_file(asr_path, vad_path)
            .map_err(|e| WorkerError::InvalidInput(format!("Failed to load TinyASR models: {e}")))?
    } else {
        let asr_bytes = read_maybe_gzipped(asr_path)?;
        let vad_bytes = read_maybe_gzipped(vad_path)?;
        tinyasr::Models::load(tinyasr::Files {
            asr: &asr_bytes,
            vad: &vad_bytes,
        })
        .map_err(|e| WorkerError::InvalidInput(format!("Failed to load TinyASR models: {e}")))?
    };

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 4))
        .unwrap_or(2);
    models.set_threads(threads);
    Ok(models)
}

/// Runs TinyASR's full-context second-pass transcription over 16 kHz mono `f32` samples.
pub fn transcribe_pcm_f32(
    models: &tinyasr::Models,
    samples: &[f32],
    preferred_lang: &str,
) -> Result<Vec<TranscriptWord>, WorkerError> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }

    let langs = models.langs();
    let lang = if langs.iter().any(|l| l.eq_ignore_ascii_case(preferred_lang)) {
        preferred_lang
    } else if let Some(first) = langs.first() {
        first
    } else {
        return Err(WorkerError::InvalidInput(
            "TinyASR model contains no languages".to_owned(),
        ));
    };

    let mut tx = tinyasr::Transcription::new(models, lang, tinyasr::DEFAULT_BEAM)
        .map_err(|e| WorkerError::InvalidInput(format!("TinyASR init failed: {e}")))?;

    let mut words = Vec::new();
    const CHUNK_SAMPLES: usize = (tinyasr::SAMPLE_RATE as usize) * 4;
    for chunk in samples.chunks(CHUNK_SAMPLES) {
        tx.push(chunk);
        for piece in tx.by_ref() {
            words.extend(piece.into_iter().map(TranscriptWord::from));
        }
    }
    tx.finish();
    for piece in tx {
        words.extend(piece.into_iter().map(TranscriptWord::from));
    }

    Ok(words)
}

/// Transcribes raw 16 kHz mono `f32` PCM samples using the installed TinyASR pack in `registry`.
pub fn transcribe_pcm_with_registry(
    samples: &[f32],
    registry: &AiPackRegistry,
) -> Result<String, WorkerError> {
    let asr_path = registry.require_installed(AiPackId::TinyAsrSpeech)?;
    let vad_path = registry.tinyasr_vad_path();
    if !vad_path.is_file() {
        return Err(WorkerError::InvalidInput(
            "TinyASR VAD companion file is missing. Re-download 'TinyASR Speech' in Settings -> Local AI."
                .to_owned(),
        ));
    }
    let models = load_tinyasr_models(&asr_path, &vad_path)?;
    let words = transcribe_pcm_f32(&models, samples, "en")?;
    Ok(join_transcript_words(&words))
}

/// Offline audio/video transcription powered by TinyASR (`ffmpeg` on `PATH` + `AiPackId::TinyAsrSpeech`).
///
/// Returns `(JobOutcome, Option<clipboard_text>)`. When `mode` is [`TranscribeOutputMode::CopyText`],
/// the full punctuated transcript is returned in the second tuple element for clipboard copy.
pub fn transcribe_media(
    input: &Path,
    mode: TranscribeOutputMode,
    registry: &AiPackRegistry,
    undo: &UndoStore,
) -> Result<(JobOutcome, Option<String>), WorkerError> {
    transcribe_media_with_ffmpeg(Path::new("ffmpeg"), input, mode, registry, undo)
}

/// Offline audio/video transcription using an explicit `ffmpeg` binary path.
pub fn transcribe_media_with_ffmpeg(
    ffmpeg_bin: &Path,
    input: &Path,
    mode: TranscribeOutputMode,
    registry: &AiPackRegistry,
    undo: &UndoStore,
) -> Result<(JobOutcome, Option<String>), WorkerError> {
    if !input.is_file() {
        return Err(WorkerError::InvalidInput(format!(
            "source media file does not exist: {}",
            input.display()
        )));
    }

    let asr_path = registry.require_installed(AiPackId::TinyAsrSpeech)?;
    let vad_path = registry.tinyasr_vad_path();
    if !vad_path.is_file() {
        return Err(WorkerError::InvalidInput(
            "TinyASR VAD companion file is missing. Re-download 'TinyASR Speech' in Settings -> Local AI."
                .to_owned(),
        ));
    }

    let samples = extract_audio_pcm_f32(ffmpeg_bin, input)?;
    let models = load_tinyasr_models(&asr_path, &vad_path)?;
    let words = transcribe_pcm_f32(&models, &samples, "en")?;
    let transcript = join_transcript_words(&words);

    if transcript.trim().is_empty() {
        return Ok((
            JobOutcome {
                summary: "No speech detected".to_owned(),
                primary_output: None,
                undo_id: None,
            },
            None,
        ));
    }

    match mode {
        TranscribeOutputMode::CopyText => {
            let word_count = transcript.split_whitespace().count();
            Ok((
                JobOutcome {
                    summary: format!("Copied transcript ({word_count} words)"),
                    primary_output: None,
                    undo_id: None,
                },
                Some(transcript),
            ))
        }
        TranscribeOutputMode::TxtFile => {
            let out_path = unique_sibling_path(input, "_transcript", "txt");
            fs::write(&out_path, format!("{transcript}\n").as_bytes())?;
            let undo_id = undo.record(&UndoEntry {
                action: "Transcribe audio to .txt".to_owned(),
                created_outputs: vec![out_path.clone()],
                moved_pairs: vec![],
            })?;
            let word_count = transcript.split_whitespace().count();
            Ok((
                JobOutcome {
                    summary: format!("Saved transcript .txt ({word_count} words)"),
                    primary_output: Some(out_path),
                    undo_id: Some(undo_id),
                },
                None,
            ))
        }
        TranscribeOutputMode::SrtFile => {
            let srt = format_srt_subtitles(&words);
            let out_path = unique_sibling_path(input, "", "srt");
            fs::write(&out_path, srt.as_bytes())?;
            let undo_id = undo.record(&UndoEntry {
                action: "Transcribe audio to .srt".to_owned(),
                created_outputs: vec![out_path.clone()],
                moved_pairs: vec![],
            })?;
            let cue_count = srt.split("\n\n").filter(|s| !s.trim().is_empty()).count();
            Ok((
                JobOutcome {
                    summary: format!("Saved subtitles .srt ({cue_count} cues)"),
                    primary_output: Some(out_path),
                    undo_id: Some(undo_id),
                },
                None,
            ))
        }
    }
}

const WAVEFORM_HISTORY: usize = 64;
/// Exact 125 ms of 16 kHz mono s16le PCM per waveform bar (8 bars/sec — matching iOS WhatsApp & Hex).
const WAVEFORM_BAR_SECS: f32 = 0.125;
const WAVEFORM_CHUNK_BYTES: usize = 4000;

fn compute_pcm_chunk_level(chunk: &[u8]) -> f32 {
    let sample_count = chunk.len() / 2;
    if sample_count == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for pair in chunk.chunks_exact(2) {
        let s = f64::from(i16::from_le_bytes([pair[0], pair[1]])) / 32768.0;
        sum_sq += s * s;
    }
    let rms = (sum_sq / sample_count as f64).sqrt() as f32;
    // Gentle perceptual curve: silence stays near 0, natural speech rises smoothly into 0.25..0.92.
    (rms * 4.4).sqrt().clamp(0.0, 1.0)
}

/// Non-blocking, cross-platform microphone recorder capturing 16 kHz mono `s16le` PCM off the UI thread.
pub struct DictationRecorder {
    child: Mutex<Option<Child>>,
    buffer: Arc<Mutex<Vec<u8>>>,
    levels: Arc<Mutex<VecDeque<f32>>>,
    last_bar_at: Arc<Mutex<Instant>>,
    stopped: Arc<AtomicBool>,
    reader_thread: Mutex<Option<JoinHandle<()>>>,
}

impl DictationRecorder {
    /// Starts capturing microphone audio via the best available native CLI tool on this OS.
    ///
    /// - Linux: `pw-record` (PipeWire) -> `parec` (PulseAudio) -> `arecord` (ALSA) -> `ffmpeg -f pulse`
    /// - macOS: `ffmpeg -f avfoundation -i :0`
    /// - Windows: `ffmpeg -f dshow -i audio=default`
    pub fn start() -> Result<Self, WorkerError> {
        let mut child = spawn_mic_capture()?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| WorkerError::CommandFailed {
                cmd: "microphone".to_owned(),
                status: None,
                stderr: "Failed to capture microphone stdout stream".to_owned(),
            })?;

        let buffer = Arc::new(Mutex::new(Vec::with_capacity(16_000 * 2 * 10)));
        let levels = Arc::new(Mutex::new(VecDeque::with_capacity(WAVEFORM_HISTORY)));
        let last_bar_at = Arc::new(Mutex::new(Instant::now()));
        let stopped = Arc::new(AtomicBool::new(false));
        let buf_bg = Arc::clone(&buffer);
        let levels_bg = Arc::clone(&levels);
        let last_bar_bg = Arc::clone(&last_bar_at);
        let stopped_bg = Arc::clone(&stopped);

        let reader_thread = std::thread::spawn(move || {
            let mut reader = stdout;
            let mut chunk = [0u8; 2048];
            let mut level_acc = Vec::with_capacity(WAVEFORM_CHUNK_BYTES * 2);
            let mut smoothed = 0.0_f32;
            while !stopped_bg.load(Ordering::Acquire) {
                match reader.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        let slice = &chunk[..n];
                        if let Ok(mut guard) = buf_bg.lock() {
                            if guard.len() >= MAX_DICTATION_BYTES {
                                stopped_bg.store(true, Ordering::Release);
                                break;
                            }
                            let remaining = MAX_DICTATION_BYTES.saturating_sub(guard.len());
                            guard.extend_from_slice(&slice[..n.min(remaining)]);
                        }
                        level_acc.extend_from_slice(slice);
                        while level_acc.len() >= WAVEFORM_CHUNK_BYTES {
                            let raw = compute_pcm_chunk_level(&level_acc[..WAVEFORM_CHUNK_BYTES]);
                            level_acc.drain(..WAVEFORM_CHUNK_BYTES);
                            // Smooth attack/release contour so bars form calm, fluid voice shapes.
                            let alpha = if raw > smoothed { 0.62 } else { 0.36 };
                            smoothed = smoothed * (1.0 - alpha) + raw * alpha;
                            if let Ok(mut lguard) = levels_bg.lock() {
                                if lguard.len() >= WAVEFORM_HISTORY {
                                    lguard.pop_front();
                                }
                                lguard.push_back(smoothed);
                            }
                            if let Ok(mut tguard) = last_bar_bg.lock() {
                                *tguard = Instant::now();
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        Ok(Self {
            child: Mutex::new(Some(child)),
            buffer,
            levels,
            last_bar_at,
            stopped,
            reader_thread: Mutex::new(Some(reader_thread)),
        })
    }

    /// Returns the most recent `count` normalized audio levels (`0.0..=1.0`),
    /// right-aligned so newly spoken bars scroll in from the right edge, along with
    /// the smooth `0.0..=1.0` sub-bar scroll phase for fluid 60 fps gliding.
    pub fn recent_levels_with_phase(&self, count: usize) -> (Vec<f32>, f32) {
        let mut out = vec![0.0_f32; count];
        if count == 0 {
            return (out, 0.0);
        }
        let has_data = if let Ok(guard) = self.levels.lock() {
            let take = guard.len().min(count);
            let dst_start = count - take;
            let src_start = guard.len() - take;
            for i in 0..take {
                out[dst_start + i] = guard[src_start + i];
            }
            !guard.is_empty()
        } else {
            false
        };
        let phase = if has_data {
            self.last_bar_at
                .lock()
                .map(|t| (t.elapsed().as_secs_f32() / WAVEFORM_BAR_SECS).clamp(0.0, 1.0))
                .unwrap_or(0.0)
        } else {
            0.0
        };
        (out, phase)
    }

    /// Returns `true` if the recorder hit the max duration cap or ended on its own.
    pub fn is_finished(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    /// Stops recording cleanly and returns all captured 16 kHz mono `f32` audio samples.
    pub fn stop_and_take_pcm(&self) -> Vec<f32> {
        self.stop_child();
        let raw = self
            .buffer
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default();
        pcm_i16_le_to_f32(&raw)
    }

    /// Cancels recording and discards captured audio immediately.
    pub fn cancel(&self) {
        self.stop_child();
        if let Ok(mut guard) = self.buffer.lock() {
            guard.clear();
        }
    }

    fn stop_child(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Ok(mut guard) = self.reader_thread.lock() {
            if let Some(handle) = guard.take() {
                let _ = handle.join();
            }
        }
    }
}

impl Drop for DictationRecorder {
    fn drop(&mut self) {
        self.stop_child();
    }
}

fn spawn_mic_capture() -> Result<Child, WorkerError> {
    #[cfg(target_os = "macos")]
    let candidates: &[(&str, &[&str])] = &[(
        "ffmpeg",
        &[
            "-nostdin",
            "-v",
            "error",
            "-f",
            "avfoundation",
            "-i",
            ":0",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "pipe:1",
        ],
    )];

    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[(
        "ffmpeg",
        &[
            "-nostdin",
            "-v",
            "error",
            "-f",
            "dshow",
            "-i",
            "audio=default",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "pipe:1",
        ],
    )];

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let candidates: &[(&str, &[&str])] = &[
        (
            "pw-record",
            &["--raw", "--format=s16", "--rate=16000", "--channels=1", "-"],
        ),
        (
            "parec",
            &["--format=s16le", "--rate=16000", "--channels=1", "--raw"],
        ),
        (
            "arecord",
            &[
                "-q", "-f", "S16_LE", "-r", "16000", "-c", "1", "-t", "raw", "-",
            ],
        ),
        (
            "ffmpeg",
            &[
                "-nostdin", "-v", "error", "-f", "pulse", "-i", "default", "-ac", "1", "-ar",
                "16000", "-f", "s16le", "pipe:1",
            ],
        ),
    ];

    let mut last_err = String::new();
    for &(program, args) in candidates {
        match Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => return Ok(child),
            Err(err) => {
                last_err = format!("{program}: {err}");
            }
        }
    }

    Err(WorkerError::CommandFailed {
        cmd: "microphone".to_owned(),
        status: None,
        stderr: format!(
            "No microphone capture tool available ({last_err}). Install pipewire/pw-record or ffmpeg."
        ),
    })
}
