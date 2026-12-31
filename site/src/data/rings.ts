export type RingCategoryId =
  | "images"
  | "video"
  | "audio"
  | "pdf"
  | "files"
  | "starter";

export type WheelStyle = "Ring" | "Glass" | "Mono";
export type WheelMaterial = "Clear" | "Frosted" | "Solid";

export type ActionKind = "file" | "clipboard" | "panel";

export interface EstimateInfo {
  label: string;
  badge: string;
  badgeTone?: "green" | "accent" | "neutral";
  headline: string;
  sub: string;
  barPercent: number;
}

export interface SubRingOption {
  id: string;
  label: string;
  preview: string;
  resultToast: string;
  actionKind?: ActionKind;
  estimate?: EstimateInfo;
}

export interface RingSlice {
  id: string;
  label: string;
  description: string;
  resultToast?: string;
  actionKind?: ActionKind;
  estimate?: EstimateInfo;
  subRing?: {
    title: string;
    options: SubRingOption[];
  };
}

export interface ExtraTool {
  name: string;
  detail: string;
}

export interface RingDefinition {
  id: RingCategoryId;
  name: string;
  sampleFile: string;
  sampleSize: string;
  triggerHint: string;
  tagline: string;
  defaultEstimate: EstimateInfo;
  defaultUndoResult: string;
  defaultUndoSub: string;
  slices: RingSlice[];
  alsoInRing: ExtraTool[];
}

export const RINGS: RingDefinition[] = [
  {
    id: "images",
    name: "Images",
    sampleFile: "hero_shot.png",
    sampleSize: "446 KB",
    triggerHint: "While dragging a photo",
    tagline:
      "Convert, compress with live off-thread size estimates, crop in the Crop Studio, or run local AI — including HEIC, AVIF & JXL.",
    defaultEstimate: {
      label: "Live Estimate",
      badge: "-68%",
      badgeTone: "green",
      headline: "446 KB → ~142 KB",
      sub: "Computed off UI thread",
      barPercent: 32,
    },
    defaultUndoResult: "hero_shot_q75.jpg · -68%",
    defaultUndoSub: "Non-destructive sibling saved",
    slices: [
      {
        id: "img-compress",
        label: "Compress",
        description:
          "Lossy or balanced compression with live size savings preview.",
        estimate: {
          label: "Live Estimate",
          badge: "-68%",
          badgeTone: "green",
          headline: "446 KB → ~142 KB",
          sub: "Pick 60%–95% inside sub-ring",
          barPercent: 32,
        },
        subRing: {
          title: "Compress",
          options: [
            {
              id: "q60",
              label: "60%",
              preview: "60% · ~94 KB (-79%)",
              resultToast: "Saved hero_shot_q60.jpg (-79%)",
              actionKind: "file",
              estimate: {
                label: "Live Estimate",
                badge: "-79%",
                badgeTone: "green",
                headline: "446 KB → ~94 KB",
                sub: "Quality 60% · Compact web copy",
                barPercent: 21,
              },
            },
            {
              id: "q75",
              label: "75%",
              preview: "75% · ~142 KB (-68%)",
              resultToast: "Saved hero_shot_q75.jpg (-68%)",
              actionKind: "file",
              estimate: {
                label: "Live Estimate",
                badge: "-68%",
                badgeTone: "green",
                headline: "446 KB → ~142 KB",
                sub: "Quality 75% · Balanced default",
                barPercent: 32,
              },
            },
            {
              id: "q85",
              label: "85%",
              preview: "85% · ~208 KB (-53%)",
              resultToast: "Saved hero_shot_q85.jpg (-53%)",
              actionKind: "file",
              estimate: {
                label: "Live Estimate",
                badge: "-53%",
                badgeTone: "green",
                headline: "446 KB → ~208 KB",
                sub: "Quality 85% · Crisp detail",
                barPercent: 47,
              },
            },
            {
              id: "q95",
              label: "95%",
              preview: "95% · ~318 KB (-28%)",
              resultToast: "Saved hero_shot_q95.jpg (-28%)",
              actionKind: "file",
              estimate: {
                label: "Live Estimate",
                badge: "-28%",
                badgeTone: "green",
                headline: "446 KB → ~318 KB",
                sub: "Quality 95% · Archive grade",
                barPercent: 72,
              },
            },
          ],
        },
      },
      {
        id: "img-convert",
        label: "Convert",
        description: "Instant format conversion to PNG, JPG, or WebP.",
        estimate: {
          label: "Format Convert",
          badge: "3 formats",
          badgeTone: "accent",
          headline: "PNG / HEIC / AVIF → WebP",
          sub: "Collision-safe sibling beside source",
          barPercent: 44,
        },
        subRing: {
          title: "Convert",
          options: [
            {
              id: "png",
              label: "PNG",
              preview: "Convert image to lossless PNG",
              resultToast: "Saved hero_shot_converted.png",
              actionKind: "file",
              estimate: {
                label: "Format Convert",
                badge: "Lossless",
                badgeTone: "accent",
                headline: "446 KB → ~438 KB",
                sub: "Lossless PNG · Alpha preserved",
                barPercent: 98,
              },
            },
            {
              id: "jpg",
              label: "JPG",
              preview: "Convert image to compact JPG",
              resultToast: "Saved hero_shot.jpg",
              actionKind: "file",
              estimate: {
                label: "Format Convert",
                badge: "-64%",
                badgeTone: "green",
                headline: "446 KB → ~160 KB",
                sub: "Compact JPG · Universal share",
                barPercent: 36,
              },
            },
            {
              id: "webp",
              label: "WebP",
              preview: "Convert image to modern WebP",
              resultToast: "Saved hero_shot.webp",
              actionKind: "file",
              estimate: {
                label: "Format Convert",
                badge: "-74%",
                badgeTone: "green",
                headline: "446 KB → ~116 KB",
                sub: "Modern WebP · Crisp & tiny",
                barPercent: 26,
              },
            },
          ],
        },
      },
      {
        id: "img-resize",
        label: "Resize",
        description:
          "High-quality Lanczos3 downscaling to standard dimensions.",
        estimate: {
          label: "Lanczos3 Scale",
          badge: "4 presets",
          badgeTone: "accent",
          headline: "640px – 2560px",
          sub: "Aspect ratio locked automatically",
          barPercent: 55,
        },
        subRing: {
          title: "Resize",
          options: [
            {
              id: "640",
              label: "640px",
              preview: "Resize to 640 × 360 · Compact",
              resultToast: "Saved hero_shot_640px.png",
              actionKind: "file",
              estimate: {
                label: "Lanczos3 Scale",
                badge: "640px",
                badgeTone: "green",
                headline: "640 × 360 · ~72 KB",
                sub: "Compact thumbnail · -84% size",
                barPercent: 16,
              },
            },
            {
              id: "1280",
              label: "1280px",
              preview: "Resize to 1280 × 720 · HD",
              resultToast: "Saved hero_shot_1280px.png",
              actionKind: "file",
              estimate: {
                label: "Lanczos3 Scale",
                badge: "HD",
                badgeTone: "green",
                headline: "1280 × 720 · ~178 KB",
                sub: "Standard HD · Sharp downscale",
                barPercent: 40,
              },
            },
            {
              id: "1920",
              label: "1920px",
              preview: "Resize to 1920 × 1080 · Full HD",
              resultToast: "Saved hero_shot_1920px.png",
              actionKind: "file",
              estimate: {
                label: "Lanczos3 Scale",
                badge: "1080p",
                badgeTone: "accent",
                headline: "1920 × 1080 · ~294 KB",
                sub: "Full HD · Ready for decks",
                barPercent: 66,
              },
            },
            {
              id: "2560",
              label: "2560px",
              preview: "Resize to 2560 × 1440 · QHD",
              resultToast: "Saved hero_shot_2560px.png",
              actionKind: "file",
              estimate: {
                label: "Lanczos3 Scale",
                badge: "QHD",
                badgeTone: "accent",
                headline: "2560 × 1440 · ~410 KB",
                sub: "Retina QHD · Crisp edges",
                barPercent: 92,
              },
            },
          ],
        },
      },
      {
        id: "img-crop",
        label: "Crop Studio",
        description:
          "Open the interactive Crop Studio to drag handles and frame clean crops.",
        resultToast: "Saved hero_shot_cropped.png (Crop Studio)",
        actionKind: "file",
        estimate: {
          label: "Crop Studio",
          badge: "Mini Studio",
          badgeTone: "accent",
          headline: "Drag crop region visually",
          sub: "Live preview · Non-destructive export",
          barPercent: 75,
        },
      },
      {
        id: "img-remove-bg",
        label: "Remove BG",
        description:
          "Offline background cutout saving a transparent PNG sibling.",
        resultToast: "Saved hero_shot_nobg.png",
        actionKind: "file",
        estimate: {
          label: "Local ONNX AI",
          badge: "Offline",
          badgeTone: "green",
          headline: "Alpha cutout → PNG",
          sub: "Runs locally · No cloud upload",
          barPercent: 100,
        },
      },
      {
        id: "img-share-safely",
        label: "Share Safely",
        description:
          "Strips EXIF metadata and redacts sensitive regions locally.",
        resultToast: "Saved hero_shot_safe.png (EXIF stripped)",
        actionKind: "file",
        estimate: {
          label: "Privacy Scrub",
          badge: "EXIF Clean",
          badgeTone: "green",
          headline: "GPS & camera tags stripped",
          sub: "Safe copy saved beside original",
          barPercent: 100,
        },
      },
    ],
    alsoInRing: [
      { name: "Crop Studio", detail: "Interactive visual crop with live handles" },
      { name: "HEIC / AVIF / JXL", detail: "Native cross-platform modern format decode" },
      { name: "Redact & Blur", detail: "Blur sensitive regions on-device" },
      { name: "Add Background", detail: "Pad shots with crisp color or gradient" },
      { name: "Collage", detail: "Combine multiple photos into one frame" },
      { name: "Remove BG", detail: "Local ONNX subject cutout" },
      { name: "Share Safely", detail: "Strip EXIF & GPS tags automatically" },
      { name: "QR Decode", detail: "Extract links straight to clipboard" },
    ],
  },
  {
    id: "video",
    name: "Video",
    sampleFile: "product_demo.mp4",
    sampleSize: "1.2 GB",
    triggerHint: "While dragging a video",
    tagline:
      "FFmpeg pipelines, visual Trim Studio with frame previews, and offline TinyASR transcription to clipboard, .txt, or .srt.",
    defaultEstimate: {
      label: "FFmpeg Estimate",
      badge: "-82%",
      badgeTone: "green",
      headline: "1.2 GB → ~212 MB",
      sub: "H.264 CRF 28 · Local worker",
      barPercent: 18,
    },
    defaultUndoResult: "product_demo_crf28.mp4 · -82%",
    defaultUndoSub: "Non-destructive sibling saved",
    slices: [
      {
        id: "vid-compress",
        label: "Compress",
        description:
          "Re-encode with H.264 CRF presets right from the sub-ring.",
        estimate: {
          label: "FFmpeg Estimate",
          badge: "-82%",
          badgeTone: "green",
          headline: "1.2 GB → ~212 MB",
          sub: "Pick Small, Balanced, High, or Best",
          barPercent: 18,
        },
        subRing: {
          title: "Video Compress",
          options: [
            {
              id: "crf32",
              label: "Small",
              preview: "CRF 32 · ~118 MB (-90%)",
              resultToast: "Saved product_demo_crf32.mp4 (-90%)",
              actionKind: "file",
              estimate: {
                label: "FFmpeg Estimate",
                badge: "-90%",
                badgeTone: "green",
                headline: "1.2 GB → ~118 MB",
                sub: "CRF 32 · Smallest chat-ready clip",
                barPercent: 10,
              },
            },
            {
              id: "crf28",
              label: "Balanced",
              preview: "CRF 28 · ~212 MB (-82%)",
              resultToast: "Saved product_demo_crf28.mp4 (-82%)",
              actionKind: "file",
              estimate: {
                label: "FFmpeg Estimate",
                badge: "-82%",
                badgeTone: "green",
                headline: "1.2 GB → ~212 MB",
                sub: "CRF 28 · Balanced quality & size",
                barPercent: 18,
              },
            },
            {
              id: "crf22",
              label: "High",
              preview: "CRF 22 · ~460 MB (-62%)",
              resultToast: "Saved product_demo_crf22.mp4 (-62%)",
              actionKind: "file",
              estimate: {
                label: "FFmpeg Estimate",
                badge: "-62%",
                badgeTone: "green",
                headline: "1.2 GB → ~460 MB",
                sub: "CRF 22 · High visual quality",
                barPercent: 38,
              },
            },
            {
              id: "crf18",
              label: "Best",
              preview: "CRF 18 · ~790 MB (-34%)",
              resultToast: "Saved product_demo_crf18.mp4 (-34%)",
              actionKind: "file",
              estimate: {
                label: "FFmpeg Estimate",
                badge: "-34%",
                badgeTone: "accent",
                headline: "1.2 GB → ~790 MB",
                sub: "CRF 18 · Visually lossless",
                barPercent: 66,
              },
            },
          ],
        },
      },
      {
        id: "vid-trim",
        label: "Trim Studio",
        description:
          "Open Video Trim Studio with frame strip and draggable start/end markers.",
        resultToast: "Saved product_demo_trim.mp4 (00:08 → 00:34)",
        actionKind: "file",
        estimate: {
          label: "Trim Studio",
          badge: "Mini Studio",
          badgeTone: "accent",
          headline: "Frame timeline · Drag handles",
          sub: "Precise start/end markers · Local FFmpeg",
          barPercent: 45,
        },
      },
      {
        id: "vid-transcribe",
        label: "Transcribe",
        description:
          "Offline TinyASR + Silero VAD transcription to clipboard, .txt, or .srt.",
        estimate: {
          label: "TinyASR Speech",
          badge: "Offline AI",
          badgeTone: "green",
          headline: "Copy · .txt · .srt subtitles",
          sub: "Local TinyASR + Silero VAD · Zero uploads",
          barPercent: 100,
        },
        subRing: {
          title: "Transcribe",
          options: [
            {
              id: "copy",
              label: "Copy",
              preview: "Transcribe & copy straight to clipboard",
              resultToast: "Copied transcript to clipboard",
              actionKind: "clipboard",
              estimate: {
                label: "TinyASR Speech",
                badge: "Clipboard",
                badgeTone: "green",
                headline: "Transcript copied · Offline",
                sub: "Ready to paste in docs or chat",
                barPercent: 100,
              },
            },
            {
              id: "txt",
              label: ".txt",
              preview: "Export clean plain-text transcript",
              resultToast: "Saved product_demo.txt",
              actionKind: "file",
              estimate: {
                label: "TinyASR Speech",
                badge: "Plain Text",
                badgeTone: "green",
                headline: "product_demo.txt · UTF-8",
                sub: "Clean paragraphs via Silero VAD",
                barPercent: 100,
              },
            },
            {
              id: "srt",
              label: ".srt",
              preview: "Export timecoded SRT subtitles",
              resultToast: "Saved product_demo.srt",
              actionKind: "file",
              estimate: {
                label: "TinyASR Speech",
                badge: "Subtitles",
                badgeTone: "accent",
                headline: "product_demo.srt · Timecoded",
                sub: "Ready for players, YouTube & NLEs",
                barPercent: 100,
              },
            },
          ],
        },
      },
      {
        id: "vid-gif",
        label: "To GIF",
        description:
          "Two-pass palettegen/paletteuse crisp animated GIF export.",
        resultToast: "Saved product_demo.gif",
        actionKind: "file",
        estimate: {
          label: "Two-Pass GIF",
          badge: "Palettegen",
          badgeTone: "accent",
          headline: "product_demo.gif · 15fps",
          sub: "Optimal 256-color palette for PRs",
          barPercent: 28,
        },
      },
      {
        id: "vid-audio",
        label: "Audio",
        description: "Extract audio track as MP3, M4A, WAV, or FLAC.",
        estimate: {
          label: "Audio Extract",
          badge: "4 formats",
          badgeTone: "accent",
          headline: "MP4 → MP3 / M4A / WAV / FLAC",
          sub: "Demuxes audio off the UI thread",
          barPercent: 14,
        },
        subRing: {
          title: "Extract Audio",
          options: [
            {
              id: "mp3",
              label: "MP3",
              preview: "Export audio as MP3 · ~4.2 MB",
              resultToast: "Saved product_demo.mp3",
              actionKind: "file",
              estimate: {
                label: "Audio Extract",
                badge: "MP3",
                badgeTone: "green",
                headline: "1.2 GB → ~4.2 MB MP3",
                sub: "192 kbps stereo audio track",
                barPercent: 15,
              },
            },
            {
              id: "m4a",
              label: "M4A",
              preview: "Export audio as AAC M4A · ~3.4 MB",
              resultToast: "Saved product_demo.m4a",
              actionKind: "file",
              estimate: {
                label: "Audio Extract",
                badge: "M4A",
                badgeTone: "green",
                headline: "1.2 GB → ~3.4 MB M4A",
                sub: "AAC audio · Fast & compact",
                barPercent: 12,
              },
            },
            {
              id: "wav",
              label: "WAV",
              preview: "Export uncompressed WAV · ~38 MB",
              resultToast: "Saved product_demo.wav",
              actionKind: "file",
              estimate: {
                label: "Audio Extract",
                badge: "WAV",
                badgeTone: "accent",
                headline: "Uncompressed PCM · ~38 MB",
                sub: "Lossless studio WAV track",
                barPercent: 68,
              },
            },
            {
              id: "flac",
              label: "FLAC",
              preview: "Export lossless FLAC · ~21 MB",
              resultToast: "Saved product_demo.flac",
              actionKind: "file",
              estimate: {
                label: "Audio Extract",
                badge: "FLAC",
                badgeTone: "accent",
                headline: "Lossless FLAC · ~21 MB",
                sub: "Bit-exact compressed audio",
                barPercent: 45,
              },
            },
          ],
        },
      },
      {
        id: "vid-speed",
        label: "Speed",
        description: "Retime playback from 0.5× slow-mo up to 2.0×.",
        estimate: {
          label: "Retime Video",
          badge: "0.5× – 2×",
          badgeTone: "accent",
          headline: "Pitch-safe playback speed",
          sub: "Syncs video PTS & audio atempo",
          barPercent: 50,
        },
        subRing: {
          title: "Speed",
          options: [
            {
              id: "05",
              label: "0.5×",
              preview: "0.5× · Half speed (slow-mo)",
              resultToast: "Saved product_demo_0.5x.mp4",
              actionKind: "file",
              estimate: {
                label: "Retime Video",
                badge: "0.5×",
                badgeTone: "accent",
                headline: "Half speed · Slow-motion",
                sub: "2× duration · Smooth playback",
                barPercent: 25,
              },
            },
            {
              id: "075",
              label: "0.75×",
              preview: "0.75× · Slightly slower",
              resultToast: "Saved product_demo_0.75x.mp4",
              actionKind: "file",
              estimate: {
                label: "Retime Video",
                badge: "0.75×",
                badgeTone: "accent",
                headline: "0.75× · Relaxed pace",
                sub: "Pitch-preserved audio filter",
                barPercent: 38,
              },
            },
            {
              id: "125",
              label: "1.25×",
              preview: "1.25× · Slightly faster",
              resultToast: "Saved product_demo_1.25x.mp4",
              actionKind: "file",
              estimate: {
                label: "Retime Video",
                badge: "1.25×",
                badgeTone: "green",
                headline: "1.25× · Snappy demo pace",
                sub: "20% shorter · Pitch preserved",
                barPercent: 62,
              },
            },
            {
              id: "15",
              label: "1.5×",
              preview: "1.5× · Fast playback",
              resultToast: "Saved product_demo_1.5x.mp4",
              actionKind: "file",
              estimate: {
                label: "Retime Video",
                badge: "1.5×",
                badgeTone: "green",
                headline: "1.5× · Fast walkthrough",
                sub: "33% shorter · Clean audio",
                barPercent: 78,
              },
            },
            {
              id: "20",
              label: "2.0×",
              preview: "2.0× · Double speed",
              resultToast: "Saved product_demo_2.0x.mp4",
              actionKind: "file",
              estimate: {
                label: "Retime Video",
                badge: "2.0×",
                badgeTone: "green",
                headline: "2.0× · Timelapse speed",
                sub: "50% shorter · Crisp frames",
                barPercent: 100,
              },
            },
          ],
        },
      },
    ],
    alsoInRing: [
      { name: "Trim Studio", detail: "Drag start & end markers on a frame timeline" },
      { name: "Transcribe (.srt)", detail: "Offline TinyASR captions & transcripts" },
      { name: "Remove Audio", detail: "Keep crisp silent video track only" },
      { name: "Join Clips", detail: "Stitch multiple videos into one file" },
    ],
  },
  {
    id: "audio",
    name: "Audio",
    sampleFile: "podcast_clip.wav",
    sampleSize: "18.4 MB",
    triggerHint: "While dragging a track or memo",
    tagline:
      "Transcode, visually trim in Audio Trim Studio, retime tempo, or transcribe offline with TinyASR.",
    defaultEstimate: {
      label: "Audio Transcode",
      badge: "-91%",
      badgeTone: "green",
      headline: "18.4 MB → ~1.7 MB",
      sub: "AAC M4A · Local FFmpeg worker",
      barPercent: 12,
    },
    defaultUndoResult: "podcast_clip.m4a · -91%",
    defaultUndoSub: "Non-destructive sibling saved",
    slices: [
      {
        id: "aud-convert",
        label: "Convert",
        description: "Export to MP3, M4A, WAV, or FLAC.",
        estimate: {
          label: "Audio Transcode",
          badge: "-91%",
          badgeTone: "green",
          headline: "18.4 MB → ~1.7 MB",
          sub: "Pick MP3, M4A, WAV, or FLAC",
          barPercent: 12,
        },
        subRing: {
          title: "Convert Audio",
          options: [
            {
              id: "mp3",
              label: "MP3",
              preview: "Export audio as MP3 · ~2.1 MB (-88%)",
              resultToast: "Saved podcast_clip.mp3 (-88%)",
              actionKind: "file",
              estimate: {
                label: "Audio Transcode",
                badge: "-88%",
                badgeTone: "green",
                headline: "18.4 MB → ~2.1 MB",
                sub: "MP3 192 kbps · Share anywhere",
                barPercent: 14,
              },
            },
            {
              id: "m4a",
              label: "M4A",
              preview: "Export audio as AAC M4A · ~1.7 MB (-91%)",
              resultToast: "Saved podcast_clip.m4a (-91%)",
              actionKind: "file",
              estimate: {
                label: "Audio Transcode",
                badge: "-91%",
                badgeTone: "green",
                headline: "18.4 MB → ~1.7 MB",
                sub: "AAC M4A · Crisp voice memo",
                barPercent: 10,
              },
            },
            {
              id: "wav",
              label: "WAV",
              preview: "Export uncompressed WAV · 18.4 MB",
              resultToast: "Saved podcast_clip_copy.wav",
              actionKind: "file",
              estimate: {
                label: "Audio Transcode",
                badge: "PCM",
                badgeTone: "accent",
                headline: "18.4 MB → 18.4 MB",
                sub: "Uncompressed studio WAV",
                barPercent: 100,
              },
            },
            {
              id: "flac",
              label: "FLAC",
              preview: "Export lossless FLAC · ~9.6 MB (-48%)",
              resultToast: "Saved podcast_clip.flac (-48%)",
              actionKind: "file",
              estimate: {
                label: "Audio Transcode",
                badge: "-48%",
                badgeTone: "green",
                headline: "18.4 MB → ~9.6 MB",
                sub: "Lossless FLAC archive",
                barPercent: 52,
              },
            },
          ],
        },
      },
      {
        id: "aud-trim",
        label: "Trim Studio",
        description:
          "Open Audio Trim Studio with waveform timeline and draggable handles.",
        resultToast: "Saved podcast_clip_trim.wav (00:05 → 00:42)",
        actionKind: "file",
        estimate: {
          label: "Trim Studio",
          badge: "Mini Studio",
          badgeTone: "accent",
          headline: "Waveform timeline · Drag handles",
          sub: "Precise start/end cut · Original safe",
          barPercent: 48,
        },
      },
      {
        id: "aud-transcribe",
        label: "Transcribe",
        description:
          "Offline TinyASR + Silero VAD transcription to clipboard, .txt, or .srt.",
        estimate: {
          label: "TinyASR Speech",
          badge: "Offline AI",
          badgeTone: "green",
          headline: "Copy · .txt · .srt subtitles",
          sub: "Runs locally · Zero cloud uploads",
          barPercent: 100,
        },
        subRing: {
          title: "Transcribe",
          options: [
            {
              id: "copy",
              label: "Copy",
              preview: "Transcribe & copy straight to clipboard",
              resultToast: "Copied transcript to clipboard",
              actionKind: "clipboard",
              estimate: {
                label: "TinyASR Speech",
                badge: "Clipboard",
                badgeTone: "green",
                headline: "Transcript copied · Offline",
                sub: "Instant paste into notes or Slack",
                barPercent: 100,
              },
            },
            {
              id: "txt",
              label: ".txt",
              preview: "Export plain-text transcript (.txt)",
              resultToast: "Saved podcast_clip.txt",
              actionKind: "file",
              estimate: {
                label: "TinyASR Speech",
                badge: "Plain Text",
                badgeTone: "green",
                headline: "podcast_clip.txt · UTF-8",
                sub: "Silero VAD segmented transcript",
                barPercent: 100,
              },
            },
            {
              id: "srt",
              label: ".srt",
              preview: "Export timecoded subtitles (.srt)",
              resultToast: "Saved podcast_clip.srt",
              actionKind: "file",
              estimate: {
                label: "TinyASR Speech",
                badge: "Subtitles",
                badgeTone: "accent",
                headline: "podcast_clip.srt · Timecoded",
                sub: "Exact speech timestamps locally",
                barPercent: 100,
              },
            },
          ],
        },
      },
      {
        id: "aud-speed",
        label: "Speed",
        description: "Adjust audio tempo cleanly without pitch drift.",
        estimate: {
          label: "Pitch-Safe Tempo",
          badge: "0.75× – 2×",
          badgeTone: "accent",
          headline: "Natural voice retiming",
          sub: "FFmpeg atempo · No chipmunk pitch",
          barPercent: 60,
        },
        subRing: {
          title: "Speed",
          options: [
            {
              id: "075",
              label: "0.75×",
              preview: "0.75× · Slower playback",
              resultToast: "Saved podcast_clip_0.75x.wav",
              actionKind: "file",
              estimate: {
                label: "Pitch-Safe Tempo",
                badge: "0.75×",
                badgeTone: "accent",
                headline: "0.75× · Clear transcription",
                sub: "Slower without pitch drop",
                barPercent: 35,
              },
            },
            {
              id: "125",
              label: "1.25×",
              preview: "1.25× · Slightly faster",
              resultToast: "Saved podcast_clip_1.25x.wav",
              actionKind: "file",
              estimate: {
                label: "Pitch-Safe Tempo",
                badge: "1.25×",
                badgeTone: "green",
                headline: "1.25× · Podcast listen speed",
                sub: "20% shorter · Crisp voice",
                barPercent: 60,
              },
            },
            {
              id: "15",
              label: "1.5×",
              preview: "1.5× · Fast playback",
              resultToast: "Saved podcast_clip_1.5x.wav",
              actionKind: "file",
              estimate: {
                label: "Pitch-Safe Tempo",
                badge: "1.5×",
                badgeTone: "green",
                headline: "1.5× · Quick review pace",
                sub: "33% shorter · Natural pitch",
                barPercent: 78,
              },
            },
            {
              id: "20",
              label: "2.0×",
              preview: "2.0× · Double speed",
              resultToast: "Saved podcast_clip_2.0x.wav",
              actionKind: "file",
              estimate: {
                label: "Pitch-Safe Tempo",
                badge: "2.0×",
                badgeTone: "green",
                headline: "2.0× · Double-time skim",
                sub: "Half duration · Local render",
                barPercent: 100,
              },
            },
          ],
        },
      },
      {
        id: "aud-copy",
        label: "Copy Path",
        description: "Copies the absolute path straight to your clipboard.",
        resultToast: "Copied /home/user/podcast_clip.wav",
        actionKind: "clipboard",
        estimate: {
          label: "Clipboard",
          badge: "Instant",
          badgeTone: "accent",
          headline: "/home/user/podcast_clip.wav",
          sub: "Ready to paste in terminal or DAW",
          barPercent: 100,
        },
      },
    ],
    alsoInRing: [
      { name: "Audio Trim Studio", detail: "Drag start & end handles on a live timeline" },
      { name: "TinyASR Transcribe", detail: "Offline speech-to-text to Copy, .txt, or .srt" },
      { name: "Pitch-Safe Tempo", detail: "0.5× to 2.0× clean retiming" },
      { name: "Collision-Safe", detail: "Originals stay untouched with Undo" },
    ],
  },
  {
    id: "pdf",
    name: "PDF",
    sampleFile: "quarterly_report.pdf",
    sampleSize: "4.8 MB",
    triggerHint: "While dragging a PDF",
    tagline:
      "PDF Redaction Studio with AI PII auto-detect & irreversible rasterized export, plus pure-Rust merge, split, compress, and OCR.",
    defaultEstimate: {
      label: "Redaction Studio",
      badge: "AI PII",
      badgeTone: "green",
      headline: "Auto-detect & burn out PII",
      sub: "Solid or Blur · Irreversible PDF export",
      barPercent: 100,
    },
    defaultUndoResult: "quarterly_report_redacted.pdf · Safe",
    defaultUndoSub: "Rasterized copy · Original untouched",
    slices: [
      {
        id: "pdf-redact",
        label: "Redact Studio",
        description:
          "Multi-page PDF Redaction Studio with AI PII auto-detect, manual boxes, Solid/Blur styles, and rasterized export.",
        resultToast: "Saved quarterly_report_redacted.pdf (4 PII regions burned)",
        actionKind: "file",
        estimate: {
          label: "Redaction Studio",
          badge: "Mini Studio",
          badgeTone: "green",
          headline: "AI PII auto-detect + manual draw",
          sub: "Click to un-redact · Ctrl+Z · Rasterized export",
          barPercent: 100,
        },
      },
      {
        id: "pdf-merge",
        label: "Merge",
        description: "Combine multiple dropped PDFs in order.",
        resultToast: "Merged into quarterly_report_merged.pdf",
        actionKind: "file",
        estimate: {
          label: "Pure-Rust Merge",
          badge: "3 → 1",
          badgeTone: "accent",
          headline: "Combine PDFs in drop order",
          sub: "Zero cloud upload · lopdf",
          barPercent: 100,
        },
      },
      {
        id: "pdf-split",
        label: "Split",
        description: "Extract clean page ranges into new PDFs.",
        resultToast: "Split pages saved beside source",
        actionKind: "file",
        estimate: {
          label: "Page Split",
          badge: "12 pages",
          badgeTone: "accent",
          headline: "Extract clean page ranges",
          sub: "Collision-safe sibling PDFs",
          barPercent: 50,
        },
      },
      {
        id: "pdf-compress",
        label: "Compress",
        description: "Stream-compress PDF objects with pure-Rust lopdf.",
        resultToast: "Saved quarterly_report_compressed.pdf (-62%)",
        actionKind: "file",
        estimate: {
          label: "PDF Compress",
          badge: "-62%",
          badgeTone: "green",
          headline: "4.8 MB → ~1.8 MB",
          sub: "Pure-Rust lopdf stream pass",
          barPercent: 38,
        },
      },
      {
        id: "pdf-images",
        label: "To Images",
        description: "Render every PDF page to crisp PNGs via pdftoppm.",
        resultToast: "Rendered 12 pages to PNG",
        actionKind: "file",
        estimate: {
          label: "Page Export",
          badge: "12 PNGs",
          badgeTone: "accent",
          headline: "Render every page at 300 DPI",
          sub: "Saved in sibling folder",
          barPercent: 85,
        },
      },
      {
        id: "pdf-ocr",
        label: "OCR",
        description: "Run offline OCR on scanned documents and embedded text.",
        resultToast: "Saved quarterly_report_ocr.txt",
        actionKind: "file",
        estimate: {
          label: "Offline OCR",
          badge: "Local AI",
          badgeTone: "green",
          headline: "Scan contracts & receipts locally",
          sub: "ONNX / Tesseract · Zero uploads",
          barPercent: 100,
        },
      },
    ],
    alsoInRing: [
      { name: "PDF Redaction Studio", detail: "AI PII auto-detect, Solid/Blur & rasterized export" },
      { name: "Password Protect", detail: "Encrypt PDFs locally via qpdf" },
      { name: "Pages to PNG", detail: "Render crisp slide images via pdftoppm" },
      { name: "Offline OCR", detail: "ONNX or Tesseract local text scan" },
    ],
  },
  {
    id: "files",
    name: "Files",
    sampleFile: "release_bundle/",
    sampleSize: "24 items",
    triggerHint: "While dragging any file or folder",
    tagline:
      "Archive, organize, rename, pin to the floating File Shelf, or run custom shell actions.",
    defaultEstimate: {
      label: "Folder Action",
      badge: "24 items",
      badgeTone: "accent",
      headline: "24 items → 4 smart folders",
      sub: "Every move logged to SQLite Undo",
      barPercent: 72,
    },
    defaultUndoResult: "release_bundle.zip · Archived",
    defaultUndoSub: "Original folder untouched",
    slices: [
      {
        id: "file-move",
        label: "Move",
        description: "Move files with native picker and full SQLite Undo.",
        resultToast: "Moved to ~/Documents (Undo ready)",
        actionKind: "file",
        estimate: {
          label: "Safe Move",
          badge: "SQLite Undo",
          badgeTone: "green",
          headline: "release_bundle/ → ~/Documents",
          sub: "1-click Undo puts files right back",
          barPercent: 100,
        },
      },
      {
        id: "file-zip",
        label: "Zip",
        description:
          "Create a collision-safe .zip archive beside your selection.",
        resultToast: "Created release_bundle.zip (-41%)",
        actionKind: "file",
        estimate: {
          label: "Zip Archive",
          badge: "-41%",
          badgeTone: "green",
          headline: "24 items → release_bundle.zip",
          sub: "Collision-safe sibling archive",
          barPercent: 59,
        },
      },
      {
        id: "file-shelf",
        label: "File Shelf",
        description:
          "Pin files to a floating shelf and drag them out to any app.",
        resultToast: "Pinned 3 files to File Shelf",
        actionKind: "panel",
        estimate: {
          label: "Floating Shelf",
          badge: "Drag Out",
          badgeTone: "accent",
          headline: "Park files above any window",
          sub: "Drag straight into Slack or email",
          barPercent: 100,
        },
      },
      {
        id: "file-rename",
        label: "Rename",
        description: "Fast inline rename with collision safety.",
        resultToast: "Renamed cleanly (Undo ready)",
        actionKind: "file",
        estimate: {
          label: "Inline Rename",
          badge: "Collision-Safe",
          badgeTone: "green",
          headline: "Rename without leaving cursor",
          sub: "Prevents accidental overwrites",
          barPercent: 100,
        },
      },
      {
        id: "file-copy",
        label: "Copy Path",
        description: "Copy absolute paths separated by newlines.",
        resultToast: "Copied path to clipboard",
        actionKind: "clipboard",
        estimate: {
          label: "Clipboard",
          badge: "Instant",
          badgeTone: "accent",
          headline: "~/Projects/release_bundle/",
          sub: "Newline-separated absolute paths",
          barPercent: 100,
        },
      },
      {
        id: "file-organize",
        label: "Organize",
        description: "Sort folder contents by file type with one-click Undo.",
        resultToast: "Organized 24 files into 4 folders",
        actionKind: "file",
        estimate: {
          label: "Auto Organize",
          badge: "4 folders",
          badgeTone: "green",
          headline: "24 items → Docs, Media, Code, Zip",
          sub: "Fully reversible via SQLite Undo",
          barPercent: 72,
        },
      },
    ],
    alsoInRing: [
      { name: "Copy To", detail: "Duplicate files via native picker + Undo" },
      { name: "File Info", detail: "Inspect size, kind, and timestamps" },
      { name: "Custom Shell", detail: "Bind {path}, {dir}, {stem}, {ext}" },
      { name: "App & URL Slices", detail: "Open files in Code, terminal, or web" },
    ],
  },
  {
    id: "starter",
    name: "Starter",
    sampleFile: "No file selected",
    sampleSize: "Anywhere",
    triggerHint: "Anywhere, no file needed",
    tagline:
      "Summon anywhere for live offline voice dictation, screenshots, color picking, clipboard history, and settings.",
    defaultEstimate: {
      label: "Live Dictation",
      badge: "TinyASR",
      badgeTone: "green",
      headline: "Speak → clipboard · 100% offline",
      sub: "Gliding waveform pill · Zero cloud calls",
      barPercent: 100,
    },
    defaultUndoResult: "Dictated 18 words → Clipboard",
    defaultUndoSub: "Transcribed locally via TinyASR",
    slices: [
      {
        id: "st-dictate",
        label: "Dictate",
        description:
          "Live offline microphone dictation with a smooth gliding waveform pill straight to clipboard.",
        resultToast: "Copied live dictation to clipboard",
        actionKind: "clipboard",
        estimate: {
          label: "Live Dictation",
          badge: "Offline AI",
          badgeTone: "green",
          headline: "Mic → TinyASR + Silero VAD",
          sub: "Gliding waveform pill · Copies text",
          barPercent: 100,
        },
      },
      {
        id: "st-screenshot",
        label: "Screenshot",
        description:
          "Capture region or screen with auto-cancelling grab management.",
        resultToast: "Saved screenshot to ~/Pictures",
        actionKind: "file",
        estimate: {
          label: "Screen Capture",
          badge: "Region",
          badgeTone: "accent",
          headline: "Capture region → ~/Pictures",
          sub: "Copies to clipboard & saves PNG",
          barPercent: 100,
        },
      },
      {
        id: "st-color",
        label: "Color Picker",
        description: "Pick any pixel hex color straight to your clipboard.",
        resultToast: "Copied #0A84FF to clipboard",
        actionKind: "clipboard",
        estimate: {
          label: "Pixel Eyedropper",
          badge: "#0A84FF",
          badgeTone: "accent",
          headline: "Sample any pixel on screen",
          sub: "Hex copied with live preview toast",
          barPercent: 100,
        },
      },
      {
        id: "st-clipboard",
        label: "Clipboard",
        description: "Auto-watched clipboard history with pin and instant copy.",
        resultToast: "Opened Clipboard History",
        actionKind: "panel",
        estimate: {
          label: "Clipboard History",
          badge: "Local DB",
          badgeTone: "green",
          headline: "Search, pin & paste past clips",
          sub: "Stored locally in SQLite",
          barPercent: 100,
        },
      },
      {
        id: "st-settings",
        label: "Settings",
        description:
          "Live style switcher, 5 screen anchors, keycap shortcut recorder, AI packs, and updater.",
        resultToast: "Opened Ring Settings",
        actionKind: "panel",
        estimate: {
          label: "Ring Settings",
          badge: "Live Config",
          badgeTone: "accent",
          headline: "Styles, anchors, shortcuts & packs",
          sub: "Writes clean plain-text rings.toml",
          barPercent: 100,
        },
      },
    ],
    alsoInRing: [
      { name: "Live Dictation", detail: "Offline TinyASR mic pill straight to clipboard" },
      { name: "Slice Editor", detail: "Visual ring & custom command builder" },
      { name: "AI Packs Manager", detail: "Background Removal, OCR & TinyASR Speech" },
      { name: "5 Screen Anchors", detail: "Center or any corner with fractional DPI" },
    ],
  },
];

export const FAQ_ITEMS = [
  {
    q: "Is RuneRing really free and open source?",
    a: "Yes. RuneRing is dual-licensed under MIT and Apache-2.0 with no subscriptions, telemetry, or paid tiers. Prebuilt binaries are published on GitHub Releases with SHA256SUMS.txt checksums, or you can build from source with Cargo.",
  },
  {
    q: "How do the built-in Mini Studios work?",
    a: "When you pick Crop on an image, Trim on a video or audio file, or Redact on a PDF, RuneRing opens a compact visual studio overlay right on your desktop. You can drag crop handles, slide timeline start/end markers, or review AI-detected PII redaction boxes (with Solid/Blur styles and click-to-unredact) before exporting a collision-safe output.",
  },
  {
    q: "Does offline dictation & transcription send audio to the cloud?",
    a: "Never. Live Dictation (Starter Ring) and Audio/Video file transcription (Copy, .txt, or .srt) run 100% locally on your machine using pure-Rust Telegram TinyASR and Silero VAD after a one-time AI pack download in Settings.",
  },
  {
    q: "Is PDF redaction actually permanent or just a black box on top?",
    a: "PDF Redaction Studio exports an irreversible rasterized PDF so the underlying text and metadata inside redacted areas are genuinely burned out — while keeping your original source PDF untouched beside it with SQLite Undo.",
  },
  {
    q: "Which operating systems and desktop environments work?",
    a: "RuneRing ships natively for Linux (Wayland, Hyprland, and Omarchy with Dual Kawase layer blur and a systemd user daemon), macOS Apple Silicon (NSGlassEffectView vibrancy and drag-peek), and Windows x64 (Desktop Acrylic and a startup script).",
  },
  {
    q: "Can I add my own shell commands or scripts to a ring?",
    a: "Yes. Open the visual Slice Editor or edit rings.toml directly. Custom shell slices support {path}, {dir}, {stem}, and {ext} placeholders so you can open folders in VS Code, run custom ffmpeg flags, or trigger local scripts.",
  },
];
