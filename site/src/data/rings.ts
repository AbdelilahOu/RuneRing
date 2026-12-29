export type RingCategoryId =
  | "images"
  | "video"
  | "audio"
  | "pdf"
  | "files"
  | "starter";

export type WheelStyle = "Ring" | "Glass" | "Mono";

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

export interface RingDefinition {
  id: RingCategoryId;
  name: string;
  sampleFile: string;
  tagline: string;
  slices: RingSlice[];
}

export const RINGS: RingDefinition[] = [
  {
    id: "images",
    name: "Images",
    sampleFile: "hero_shot.png",
    tagline: "Convert, compress with live size estimates, resize, crop, or run local AI.",
    slices: [
      {
        id: "img-compress",
        label: "Compress",
        description: "Lossy or balanced compression with live size savings preview.",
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
        description: "High-quality Lanczos3 downscaling to standard dimensions.",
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
        description: "Offline background cutout saving a transparent PNG sibling.",
        resultToast: "Saved hero_shot_nobg.png",
      },
      {
        id: "img-share-safely",
        label: "Share Safely",
        description: "Strips EXIF metadata and redacts sensitive regions locally.",
        resultToast: "Saved hero_shot_safe.png (EXIF stripped)",
      },
      {
        id: "img-qr",
        label: "QR Decode",
        description: "Decodes QR payloads directly to your system clipboard.",
        resultToast: "Decoded QR payload to clipboard",
      },
    ],
  },
  {
    id: "video",
    name: "Video",
    sampleFile: "product_demo.mp4",
    tagline: "Zero-upload FFmpeg pipelines for compression, trimming, GIFs, and audio extraction.",
    slices: [
      {
        id: "vid-compress",
        label: "Compress",
        description: "Re-encode with H.264 CRF presets right from the sub-ring.",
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
            { id: "5s", label: "5s", preview: "Trim first 5 seconds", resultToast: "Saved product_demo_5s.mp4" },
            { id: "10s", label: "10s", preview: "Trim first 10 seconds", resultToast: "Saved product_demo_10s.mp4" },
            { id: "15s", label: "15s", preview: "Trim first 15 seconds", resultToast: "Saved product_demo_15s.mp4" },
            { id: "30s", label: "30s", preview: "Trim first 30 seconds", resultToast: "Saved product_demo_30s.mp4" },
            { id: "60s", label: "60s", preview: "Trim first 60 seconds", resultToast: "Saved product_demo_60s.mp4" },
          ],
        },
      },
      {
        id: "vid-gif",
        label: "To GIF",
        description: "Two-pass palettegen/paletteuse crisp animated GIF export.",
        resultToast: "Saved product_demo.gif",
      },
      {
        id: "vid-audio",
        label: "Audio",
        description: "Extract audio track as MP3, M4A, WAV, or FLAC.",
        subRing: {
          title: "Extract Audio",
          options: [
            { id: "mp3", label: "MP3", preview: "Export audio as MP3", resultToast: "Saved product_demo.mp3" },
            { id: "m4a", label: "M4A", preview: "Export audio as AAC M4A", resultToast: "Saved product_demo.m4a" },
            { id: "wav", label: "WAV", preview: "Export uncompressed WAV", resultToast: "Saved product_demo.wav" },
            { id: "flac", label: "FLAC", preview: "Export lossless FLAC", resultToast: "Saved product_demo.flac" },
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
            { id: "05", label: "0.5×", preview: "0.5× · Half speed (slow-mo)", resultToast: "Saved product_demo_0.5x.mp4" },
            { id: "075", label: "0.75×", preview: "0.75× · Slightly slower", resultToast: "Saved product_demo_0.75x.mp4" },
            { id: "125", label: "1.25×", preview: "1.25× · Slightly faster", resultToast: "Saved product_demo_1.25x.mp4" },
            { id: "15", label: "1.5×", preview: "1.5× · Fast playback", resultToast: "Saved product_demo_1.5x.mp4" },
            { id: "20", label: "2.0×", preview: "2.0× · Double speed", resultToast: "Saved product_demo_2.0x.mp4" },
          ],
        },
      },
    ],
  },
  {
    id: "audio",
    name: "Audio",
    sampleFile: "podcast_clip.wav",
    tagline: "Transcode, trim, and retime audio tracks completely offline.",
    slices: [
      {
        id: "aud-convert",
        label: "Convert",
        description: "Export to MP3, M4A, WAV, or FLAC.",
        subRing: {
          title: "Convert Audio",
          options: [
            { id: "mp3", label: "MP3", preview: "Export audio as MP3", resultToast: "Saved podcast_clip.mp3" },
            { id: "m4a", label: "M4A", preview: "Export audio as AAC M4A", resultToast: "Saved podcast_clip.m4a" },
            { id: "wav", label: "WAV", preview: "Export uncompressed WAV", resultToast: "Saved podcast_clip.wav" },
            { id: "flac", label: "FLAC", preview: "Export lossless FLAC", resultToast: "Saved podcast_clip.flac" },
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
            { id: "5s", label: "5s", preview: "Trim first 5 seconds", resultToast: "Saved podcast_clip_5s.wav" },
            { id: "15s", label: "15s", preview: "Trim first 15 seconds", resultToast: "Saved podcast_clip_15s.wav" },
            { id: "30s", label: "30s", preview: "Trim first 30 seconds", resultToast: "Saved podcast_clip_30s.wav" },
            { id: "60s", label: "60s", preview: "Trim first 60 seconds", resultToast: "Saved podcast_clip_60s.wav" },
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
            { id: "075", label: "0.75×", preview: "0.75× · Slower playback", resultToast: "Saved podcast_clip_0.75x.wav" },
            { id: "125", label: "1.25×", preview: "1.25× · Slightly faster", resultToast: "Saved podcast_clip_1.25x.wav" },
            { id: "15", label: "1.5×", preview: "1.5× · Fast playback", resultToast: "Saved podcast_clip_1.5x.wav" },
            { id: "20", label: "2.0×", preview: "2.0× · Double speed", resultToast: "Saved podcast_clip_2.0x.wav" },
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
  },
  {
    id: "pdf",
    name: "PDF",
    sampleFile: "quarterly_report.pdf",
    tagline: "Pure-Rust PDF merging, splitting, compression, text extraction, and offline OCR.",
    slices: [
      { id: "pdf-merge", label: "Merge", description: "Combine multiple dropped PDFs in order.", resultToast: "Merged into quarterly_report_merged.pdf" },
      { id: "pdf-split", label: "Split", description: "Extract clean page ranges into new PDFs.", resultToast: "Split pages saved beside source" },
      { id: "pdf-compress", label: "Compress", description: "Stream-compress PDF objects with pure-Rust lopdf.", resultToast: "Saved quarterly_report_compressed.pdf" },
      { id: "pdf-images", label: "To Images", description: "Render every PDF page to crisp PNGs via pdftoppm.", resultToast: "Rendered 12 pages to PNG" },
      { id: "pdf-text", label: "Extract", description: "Extract embedded text layers into a sibling .txt file.", resultToast: "Saved quarterly_report.txt" },
      { id: "pdf-ocr", label: "OCR", description: "Run offline OCR on scanned documents.", resultToast: "Saved quarterly_report_ocr.txt" },
    ],
  },
  {
    id: "files",
    name: "Files",
    sampleFile: "release_bundle/",
    tagline: "Archive, organize, rename, pin to the floating File Shelf, or run custom shell commands.",
    slices: [
      { id: "file-move", label: "Move", description: "Move files with native picker and full SQLite Undo.", resultToast: "Moved to ~/Documents (Undo ready)" },
      { id: "file-zip", label: "Zip", description: "Create a collision-safe .zip archive beside your selection.", resultToast: "Created release_bundle.zip" },
      { id: "file-shelf", label: "File Shelf", description: "Pin files to a floating shelf and drag them out to any app.", resultToast: "Pinned 3 files to File Shelf" },
      { id: "file-rename", label: "Rename", description: "Fast inline rename with collision safety.", resultToast: "Renamed cleanly" },
      { id: "file-copy", label: "Copy Path", description: "Copy absolute paths separated by newlines.", resultToast: "Copied path to clipboard" },
      { id: "file-organize", label: "Organize", description: "Sort folder contents by file type with one-click Undo.", resultToast: "Organized 24 files into 4 folders" },
    ],
  },
  {
    id: "starter",
    name: "Starter",
    sampleFile: "No file selected",
    tagline: "Summon anywhere without files for screenshots, color picking, clipboard history, and settings.",
    slices: [
      { id: "st-screenshot", label: "Screenshot", description: "Capture region or screen with auto-cancelling grab management.", resultToast: "Saved screenshot to ~/Pictures" },
      { id: "st-color", label: "Color Picker", description: "Pick any pixel hex color straight to your clipboard.", resultToast: "Copied #0A84FF to clipboard" },
      { id: "st-clipboard", label: "Clipboard", description: "Auto-watched clipboard history with pin and instant copy.", resultToast: "Opened Clipboard History" },
      { id: "st-settings", label: "Settings", description: "Live style switcher, keycap shortcut recorder, AI packs, and updater.", resultToast: "Opened Ring Settings" },
    ],
  },
];
