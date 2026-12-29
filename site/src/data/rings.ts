export type RingCategoryId =
  | "images"
  | "video"
  | "audio"
  | "pdf"
  | "files"
  | "starter";

export type WheelStyle = "Ring" | "Glass" | "Mono";
export type WheelMaterial = "Clear" | "Frosted" | "Solid";

export interface SubRingOption {
  id: string;
  label: string;
  preview: string;
  resultToast: string;
}

export interface RingSlice {
  id: string;
  label: string;
  description: string;
  resultToast?: string;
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
      "Convert, compress with live off-thread size estimates, resize with Lanczos3, or run local AI.",
    slices: [
      {
        id: "img-compress",
        label: "Compress",
        description:
          "Lossy or balanced compression with live size savings preview.",
        subRing: {
          title: "Compress",
          options: [
            {
              id: "q60",
              label: "60%",
              preview: "60% · ~94 KB (-79%)",
              resultToast: "Saved hero_shot_q60.jpg (-79%)",
            },
            {
              id: "q75",
              label: "75%",
              preview: "75% · ~142 KB (-68%)",
              resultToast: "Saved hero_shot_q75.jpg (-68%)",
            },
            {
              id: "q85",
              label: "85%",
              preview: "85% · ~208 KB (-53%)",
              resultToast: "Saved hero_shot_q85.jpg (-53%)",
            },
            {
              id: "q95",
              label: "95%",
              preview: "95% · ~318 KB (-28%)",
              resultToast: "Saved hero_shot_q95.jpg (-28%)",
            },
          ],
        },
      },
      {
        id: "img-convert",
        label: "Convert",
        description: "Instant format conversion to PNG, JPG, or WebP.",
        subRing: {
          title: "Convert",
          options: [
            {
              id: "png",
              label: "PNG",
              preview: "Convert image to lossless PNG",
              resultToast: "Saved hero_shot_converted.png",
            },
            {
              id: "jpg",
              label: "JPG",
              preview: "Convert image to compact JPG",
              resultToast: "Saved hero_shot.jpg",
            },
            {
              id: "webp",
              label: "WebP",
              preview: "Convert image to modern WebP",
              resultToast: "Saved hero_shot.webp",
            },
          ],
        },
      },
      {
        id: "img-resize",
        label: "Resize",
        description:
          "High-quality Lanczos3 downscaling to standard dimensions.",
        subRing: {
          title: "Resize",
          options: [
            {
              id: "640",
              label: "640px",
              preview: "Resize to 640 × 360 · Compact",
              resultToast: "Saved hero_shot_640px.png",
            },
            {
              id: "1280",
              label: "1280px",
              preview: "Resize to 1280 × 720 · HD",
              resultToast: "Saved hero_shot_1280px.png",
            },
            {
              id: "1920",
              label: "1920px",
              preview: "Resize to 1920 × 1080 · Full HD",
              resultToast: "Saved hero_shot_1920px.png",
            },
            {
              id: "2560",
              label: "2560px",
              preview: "Resize to 2560 × 1440 · QHD",
              resultToast: "Saved hero_shot_2560px.png",
            },
          ],
        },
      },
      {
        id: "img-remove-bg",
        label: "Remove BG",
        description:
          "Offline background cutout saving a transparent PNG sibling.",
        resultToast: "Saved hero_shot_nobg.png",
      },
      {
        id: "img-share-safely",
        label: "Share Safely",
        description:
          "Strips EXIF metadata and redacts sensitive regions locally.",
        resultToast: "Saved hero_shot_safe.png (EXIF stripped)",
      },
      {
        id: "img-qr",
        label: "QR Decode",
        description: "Decodes QR payloads directly to your system clipboard.",
        resultToast: "Decoded QR payload to clipboard",
      },
    ],
    alsoInRing: [
      { name: "Crop", detail: "Frame clean aspect ratios non-destructively" },
      { name: "Redact & Blur", detail: "Blur sensitive regions on-device" },
      { name: "Add Background", detail: "Pad shots with crisp color or gradient" },
      { name: "Collage", detail: "Combine multiple photos into one frame" },
      { name: "Lanczos3 Resize", detail: "640px to 2560px sharp scaling" },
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
      "Zero-upload FFmpeg pipelines for CRF compression, trimming, crisp GIFs, and audio extraction.",
    slices: [
      {
        id: "vid-compress",
        label: "Compress",
        description:
          "Re-encode with H.264 CRF presets right from the sub-ring.",
        subRing: {
          title: "Video Compress",
          options: [
            {
              id: "crf32",
              label: "Small",
              preview: "CRF 32 · Smallest file size",
              resultToast: "Saved product_demo_crf32.mp4",
            },
            {
              id: "crf28",
              label: "Balanced",
              preview: "CRF 28 · Balanced quality & size",
              resultToast: "Saved product_demo_crf28.mp4",
            },
            {
              id: "crf22",
              label: "High",
              preview: "CRF 22 · High visual quality",
              resultToast: "Saved product_demo_crf22.mp4",
            },
            {
              id: "crf18",
              label: "Best",
              preview: "CRF 18 · Visually lossless",
              resultToast: "Saved product_demo_crf18.mp4",
            },
          ],
        },
      },
      {
        id: "vid-trim",
        label: "Trim",
        description: "Cut a fast preview clip from the start of the video.",
        subRing: {
          title: "Trim",
          options: [
            {
              id: "5s",
              label: "5s",
              preview: "Trim first 5 seconds",
              resultToast: "Saved product_demo_5s.mp4",
            },
            {
              id: "10s",
              label: "10s",
              preview: "Trim first 10 seconds",
              resultToast: "Saved product_demo_10s.mp4",
            },
            {
              id: "15s",
              label: "15s",
              preview: "Trim first 15 seconds",
              resultToast: "Saved product_demo_15s.mp4",
            },
            {
              id: "30s",
              label: "30s",
              preview: "Trim first 30 seconds",
              resultToast: "Saved product_demo_30s.mp4",
            },
            {
              id: "60s",
              label: "60s",
              preview: "Trim first 60 seconds",
              resultToast: "Saved product_demo_60s.mp4",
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
      },
      {
        id: "vid-audio",
        label: "Audio",
        description: "Extract audio track as MP3, M4A, WAV, or FLAC.",
        subRing: {
          title: "Extract Audio",
          options: [
            {
              id: "mp3",
              label: "MP3",
              preview: "Export audio as MP3",
              resultToast: "Saved product_demo.mp3",
            },
            {
              id: "m4a",
              label: "M4A",
              preview: "Export audio as AAC M4A",
              resultToast: "Saved product_demo.m4a",
            },
            {
              id: "wav",
              label: "WAV",
              preview: "Export uncompressed WAV",
              resultToast: "Saved product_demo.wav",
            },
            {
              id: "flac",
              label: "FLAC",
              preview: "Export lossless FLAC",
              resultToast: "Saved product_demo.flac",
            },
          ],
        },
      },
      {
        id: "vid-speed",
        label: "Speed",
        description: "Retime playback from 0.5× slow-mo up to 2.0×.",
        subRing: {
          title: "Speed",
          options: [
            {
              id: "05",
              label: "0.5×",
              preview: "0.5× · Half speed (slow-mo)",
              resultToast: "Saved product_demo_0.5x.mp4",
            },
            {
              id: "075",
              label: "0.75×",
              preview: "0.75× · Slightly slower",
              resultToast: "Saved product_demo_0.75x.mp4",
            },
            {
              id: "125",
              label: "1.25×",
              preview: "1.25× · Slightly faster",
              resultToast: "Saved product_demo_1.25x.mp4",
            },
            {
              id: "15",
              label: "1.5×",
              preview: "1.5× · Fast playback",
              resultToast: "Saved product_demo_1.5x.mp4",
            },
            {
              id: "20",
              label: "2.0×",
              preview: "2.0× · Double speed",
              resultToast: "Saved product_demo_2.0x.mp4",
            },
          ],
        },
      },
    ],
    alsoInRing: [
      { name: "Remove Audio", detail: "Keep crisp silent video track only" },
      { name: "Save Frames", detail: "Export clean still frames from clips" },
      { name: "Join Clips", detail: "Stitch multiple videos into one file" },
      { name: "Two-Pass GIF", detail: "Custom palettegen loop for chat" },
    ],
  },
  {
    id: "audio",
    name: "Audio",
    sampleFile: "podcast_clip.wav",
    sampleSize: "18.4 MB",
    triggerHint: "While dragging a track or memo",
    tagline: "Transcode, trim, and retime audio tracks completely offline.",
    slices: [
      {
        id: "aud-convert",
        label: "Convert",
        description: "Export to MP3, M4A, WAV, or FLAC.",
        subRing: {
          title: "Convert Audio",
          options: [
            {
              id: "mp3",
              label: "MP3",
              preview: "Export audio as MP3",
              resultToast: "Saved podcast_clip.mp3",
            },
            {
              id: "m4a",
              label: "M4A",
              preview: "Export audio as AAC M4A",
              resultToast: "Saved podcast_clip.m4a",
            },
            {
              id: "wav",
              label: "WAV",
              preview: "Export uncompressed WAV",
              resultToast: "Saved podcast_clip.wav",
            },
            {
              id: "flac",
              label: "FLAC",
              preview: "Export lossless FLAC",
              resultToast: "Saved podcast_clip.flac",
            },
          ],
        },
      },
      {
        id: "aud-trim",
        label: "Trim",
        description: "Clip the first 5s–60s of an audio file.",
        subRing: {
          title: "Trim",
          options: [
            {
              id: "5s",
              label: "5s",
              preview: "Trim first 5 seconds",
              resultToast: "Saved podcast_clip_5s.wav",
            },
            {
              id: "15s",
              label: "15s",
              preview: "Trim first 15 seconds",
              resultToast: "Saved podcast_clip_15s.wav",
            },
            {
              id: "30s",
              label: "30s",
              preview: "Trim first 30 seconds",
              resultToast: "Saved podcast_clip_30s.wav",
            },
            {
              id: "60s",
              label: "60s",
              preview: "Trim first 60 seconds",
              resultToast: "Saved podcast_clip_60s.wav",
            },
          ],
        },
      },
      {
        id: "aud-speed",
        label: "Speed",
        description: "Adjust audio tempo cleanly without pitch drift.",
        subRing: {
          title: "Speed",
          options: [
            {
              id: "075",
              label: "0.75×",
              preview: "0.75× · Slower playback",
              resultToast: "Saved podcast_clip_0.75x.wav",
            },
            {
              id: "125",
              label: "1.25×",
              preview: "1.25× · Slightly faster",
              resultToast: "Saved podcast_clip_1.25x.wav",
            },
            {
              id: "15",
              label: "1.5×",
              preview: "1.5× · Fast playback",
              resultToast: "Saved podcast_clip_1.5x.wav",
            },
            {
              id: "20",
              label: "2.0×",
              preview: "2.0× · Double speed",
              resultToast: "Saved podcast_clip_2.0x.wav",
            },
          ],
        },
      },
      {
        id: "aud-copy",
        label: "Copy Path",
        description: "Copies the absolute path straight to your clipboard.",
        resultToast: "Copied /home/user/podcast_clip.wav",
      },
    ],
    alsoInRing: [
      { name: "Lossless FLAC", detail: "Archive studio stems without loss" },
      { name: "AAC M4A", detail: "Compact voice notes ready to share" },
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
      "Pure-Rust PDF merging, splitting, stream compression, text extraction, and offline OCR.",
    slices: [
      {
        id: "pdf-merge",
        label: "Merge",
        description: "Combine multiple dropped PDFs in order.",
        resultToast: "Merged into quarterly_report_merged.pdf",
      },
      {
        id: "pdf-split",
        label: "Split",
        description: "Extract clean page ranges into new PDFs.",
        resultToast: "Split pages saved beside source",
      },
      {
        id: "pdf-compress",
        label: "Compress",
        description: "Stream-compress PDF objects with pure-Rust lopdf.",
        resultToast: "Saved quarterly_report_compressed.pdf (-62%)",
      },
      {
        id: "pdf-images",
        label: "To Images",
        description: "Render every PDF page to crisp PNGs via pdftoppm.",
        resultToast: "Rendered 12 pages to PNG",
      },
      {
        id: "pdf-text",
        label: "Extract",
        description: "Extract embedded text layers into a sibling .txt file.",
        resultToast: "Saved quarterly_report.txt",
      },
      {
        id: "pdf-ocr",
        label: "OCR",
        description: "Run offline OCR on scanned documents.",
        resultToast: "Saved quarterly_report_ocr.txt",
      },
    ],
    alsoInRing: [
      { name: "Password Protect", detail: "Encrypt PDFs locally via qpdf" },
      { name: "Pure-Rust lopdf", detail: "Instant merge & text extraction" },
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
    slices: [
      {
        id: "file-move",
        label: "Move",
        description: "Move files with native picker and full SQLite Undo.",
        resultToast: "Moved to ~/Documents (Undo ready)",
      },
      {
        id: "file-zip",
        label: "Zip",
        description:
          "Create a collision-safe .zip archive beside your selection.",
        resultToast: "Created release_bundle.zip",
      },
      {
        id: "file-shelf",
        label: "File Shelf",
        description:
          "Pin files to a floating shelf and drag them out to any app.",
        resultToast: "Pinned 3 files to File Shelf",
      },
      {
        id: "file-rename",
        label: "Rename",
        description: "Fast inline rename with collision safety.",
        resultToast: "Renamed cleanly",
      },
      {
        id: "file-copy",
        label: "Copy Path",
        description: "Copy absolute paths separated by newlines.",
        resultToast: "Copied path to clipboard",
      },
      {
        id: "file-organize",
        label: "Organize",
        description: "Sort folder contents by file type with one-click Undo.",
        resultToast: "Organized 24 files into 4 folders",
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
      "Summon anywhere without files for screenshots, color picking, clipboard history, and settings.",
    slices: [
      {
        id: "st-screenshot",
        label: "Screenshot",
        description:
          "Capture region or screen with auto-cancelling grab management.",
        resultToast: "Saved screenshot to ~/Pictures",
      },
      {
        id: "st-color",
        label: "Color Picker",
        description: "Pick any pixel hex color straight to your clipboard.",
        resultToast: "Copied #0A84FF to clipboard",
      },
      {
        id: "st-clipboard",
        label: "Clipboard",
        description: "Auto-watched clipboard history with pin and instant copy.",
        resultToast: "Opened Clipboard History",
      },
      {
        id: "st-settings",
        label: "Settings",
        description:
          "Live style switcher, keycap shortcut recorder, AI packs, and updater.",
        resultToast: "Opened Ring Settings",
      },
    ],
    alsoInRing: [
      { name: "Slice Editor", detail: "Visual ring & custom command builder" },
      { name: "AI Packs Manager", detail: "Streaming ONNX pack downloads" },
      { name: "Shortcut Recorder", detail: "Live Hyprland conflict detection" },
      { name: "Self-Updater", detail: "SHA-256 verified atomic binary swap" },
    ],
  },
];

export const FAQ_ITEMS = [
  {
    q: "Is RuneRing really free and open source?",
    a: "Yes. RuneRing is dual-licensed under MIT and Apache-2.0 with zero subscriptions, zero telemetry, and zero paywalled features. Prebuilt binaries are published on GitHub Releases with SHA256SUMS.txt verification, or you can build from source with Cargo.",
  },
  {
    q: "Which operating systems and desktop environments work?",
    a: "RuneRing ships natively for Linux (Wayland/Hyprland/Omarchy with Dual Kawase layer blur and systemd user daemon), macOS Apple Silicon (native NSGlassEffectView vibrancy & drag-peek), and Windows x64 (Desktop Acrylic & startup script).",
  },
  {
    q: "Do any of my files or AI tasks get uploaded to a server?",
    a: "Never. Every conversion, FFmpeg pipeline, PDF merge, EXIF strip, background cutout, and OCR scan runs strictly on your machine. Optional ONNX AI packs download once on demand with live progress bars and work 100% offline afterward.",
  },
  {
    q: "What happens if an action modifies or moves the wrong file?",
    a: "RuneRing is non-destructive by design. Every file-creating tool writes a collision-safe sibling file instead of overwriting your original, and every action logs a record in a local SQLite Undo store so one click reverts the change.",
  },
  {
    q: "How does the Hyprland / Omarchy shortcut recorder avoid conflicts?",
    a: "When you press a key combination inside Ring Settings, RuneRing queries live bindings via hyprctl binds -j before saving. If another action already owns that key, RuneRing flags the conflict and keeps your previous shortcut; if free, it updates bindings.lua and reloads Hyprland automatically.",
  },
  {
    q: "Can I add my own shell commands or scripts to a ring?",
    a: "Yes. Open the built-in visual Slice Editor or edit rings.toml directly. Custom shell slices support {path}, {dir}, {stem}, and {ext} placeholders so you can open folders in VS Code, run custom ffmpeg flags, or trigger local scripts in one flick.",
  },
];
