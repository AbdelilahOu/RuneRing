use std::path::PathBuf;
use std::sync::Arc;

use rune::{ClipboardContent, Drag, FileDialogOptions, Pixels, TextEdit, Tx};
use runering_bridge::{apply_system_shortcut, ShortcutApplyResult, ShortcutError, SummonRequest};
use runering_core::{
    route_files, save_rings_config, step_overlay_phase, ClipboardKind, OverlayEvent, OverlayPhase,
    RingCategory, SliceAction, SliceKind, ToolId,
};
use runering_workers::{
    check_for_update, download_and_apply_update_with_progress, transcribe_pcm_with_registry,
    AiPackId, AiPackRegistry, AiPackStatus, ApplyOutcome, DictationRecorder, JobId, JobOutcome,
    JobStatus, UpdateCheckResult, DEFAULT_GITHUB_REPO,
};

use crate::app::state::{
    default_clipboard_path, default_rings_config_path, unix_now_secs, ActiveDictation, ActiveJob,
    ActiveToast, AppState,
};
use crate::dispatch::{self, ToolParams};
use crate::features::audio::trim_studio::AudioTrimState;
use crate::features::clipboard::panel::ClipboardPanelAction;
use crate::features::files::shelf::ShelfPanelAction;
use crate::features::files::tool_params::{ToolParamsAction, ToolParamsState};
use crate::features::images::crop_studio::ImageCropState;
use crate::features::pdf::redact_studio::PdfRedactState;
use crate::features::settings::ai_packs::{AiPackUiStatus, AiPacksPanelAction};
use crate::features::settings::slices::{SliceEditorAction, SLICE_ICON_PRESETS};
use crate::features::settings::{
    SettingsPanelAction, SettingsTab, ShortcutCaptureState, UpdateUiState,
};
use crate::features::studios::timeline::TimelineRange;
use crate::features::studios::{StudioAction, StudioEvent, StudioState};
use crate::features::video::trim_studio::VideoTrimState;
use crate::features::ActivePanel;
use crate::ring::sub_ring::{build_sub_ring_for_tool, format_compact_bytes, SubRingOption};
use crate::ring::ToastAction;

impl AppState {
    pub(crate) fn cancel_interactive_tool(&mut self) {
        if self.interactive_slot.cancel_active() {
            self.active_jobs.retain(|j| !j.interactive);
        }
    }

    pub(crate) fn exit_sub_ring(&mut self) {
        if self.active_sub_ring.take().is_some() {
            self.hovered_slice = None;
            if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                self.phase = OverlayPhase::Summoned;
            }
            self.sync_overlay_size();
        }
    }

    /// Stepped back navigation shared by Escape and clicking the center hub:
    /// Toast-only -> Dismiss | Panel -> Parent ring -> File context ring -> Starter ring -> Dismiss overlay.
    pub(crate) fn navigate_back_or_dismiss(&mut self, tx: Option<&mut Tx>) {
        if self.active_panel != ActivePanel::None {
            self.shortcut_capture = ShortcutCaptureState::Idle;
            self.hovered_position = None;
            self.tool_params = None;
            self.studio = None;
            self.set_active_panel(ActivePanel::None, tx);
        } else if self.active_sub_ring.is_some() {
            self.exit_sub_ring();
        } else if self.toast_only_mode {
            self.dismiss(tx);
        } else if self.category != RingCategory::Starter {
            self.files.clear();
            self.category = RingCategory::Starter;
            self.hovered_slice = None;
            if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                self.phase = OverlayPhase::Summoned;
            }
            self.sync_overlay_size();
        } else {
            self.dismiss(tx);
        }
    }

    pub(crate) fn sub_ring_preview_caption(&self) -> Option<String> {
        let sub = self.active_sub_ring.as_ref()?;
        let Some(idx) = self.hovered_slice else {
            return Some(format!("{} · Click center or Esc to go back", sub.title));
        };
        let opt = sub.options.get(idx)?;
        if let ToolParams::ImageCompress { quality } = opt.params {
            return match sub.estimate_cache.get(&quality) {
                Some(Ok(est)) => {
                    let est_str = format_compact_bytes(*est);
                    if let Some(orig) = sub.original_bytes.filter(|&o| o > 0) {
                        let diff = (orig as i64 - *est as i64) * 100 / orig as i64;
                        if diff >= 0 {
                            Some(format!("{quality}% · ~{est_str} (-{diff}%)"))
                        } else {
                            Some(format!("{quality}% · ~{est_str} (+{}%)", -diff))
                        }
                    } else {
                        Some(format!("{quality}% · ~{est_str}"))
                    }
                }
                Some(Err(_)) => Some(opt.preview.clone()),
                None => {
                    if sub.in_flight_quality == Some(quality) {
                        Some(format!("{quality}% · Estimating size…"))
                    } else {
                        Some(opt.preview.clone())
                    }
                }
            };
        }
        Some(opt.preview.clone())
    }

    pub(crate) fn maybe_request_sub_ring_hover_estimate(&mut self, idx: usize) {
        let quality = match self
            .active_sub_ring
            .as_ref()
            .and_then(|sub| sub.options.get(idx))
        {
            Some(SubRingOption {
                params: ToolParams::ImageCompress { quality },
                ..
            }) => *quality,
            _ => return,
        };
        let already_known = self.active_sub_ring.as_ref().is_some_and(|sub| {
            sub.estimate_cache.contains_key(&quality) || sub.in_flight_quality == Some(quality)
        });
        if !already_known {
            self.request_sub_ring_compress_estimate(quality);
        }
    }

    pub(crate) fn request_sub_ring_compress_estimate(&mut self, quality: u8) {
        let Some(input) = self.files.first().cloned() else {
            return;
        };
        let Some(sub) = &mut self.active_sub_ring else {
            return;
        };
        sub.estimate_seq = sub.estimate_seq.saturating_add(1);
        let seq = sub.estimate_seq;
        sub.in_flight_quality = Some(quality);

        let inbox = self.estimate_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let res =
                    runering_workers::tools::images::estimate_compressed_size(&input, quality)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((seq, quality, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_estimate_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn summon_with(&mut self, req: SummonRequest, tx: Option<&mut Tx>) {
        self.cancel_dictation_silent();
        self.files = req.paths;
        self.last_cursor = req.cursor;
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.category = route_files(&self.files);
        self.sync_overlay_size();
        self.transition(OverlayEvent::Summon, tx);
    }

    pub(crate) fn handle_dropped_files(&mut self, files: &[PathBuf], tx: Option<&mut Tx>) {
        self.files = files.to_vec();
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.category = route_files(&self.files);
        self.sync_overlay_size();
        self.transition(OverlayEvent::DropCommitted, tx);
    }

    pub(crate) fn dismiss(&mut self, tx: Option<&mut Tx>) {
        self.cancel_dictation_silent();
        self.toast_only_mode = false;
        self.hovered_position = None;
        self.pending_reshow_at = None;
        self.active_panel = ActivePanel::None;
        self.active_sub_ring = None;
        self.tool_params = None;
        self.sync_overlay_size();
        self.transition(OverlayEvent::Dismiss, tx);
    }

    pub(crate) fn persist_rings_config_async(&mut self) {
        self.config.look = self.look;
        if !self.persist_enabled {
            return;
        }
        let cfg = self.config.clone();
        let path = default_rings_config_path();
        self.workers.submit(
            move || {
                let _ = save_rings_config(&path, &cfg);
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn persist_clipboard_async(&self) {
        if !self.persist_enabled {
            return;
        }
        let history = self.clipboard.clone();
        let path = default_clipboard_path();
        self.workers.submit(
            move || {
                let _ = history.save_json(&path);
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn request_os_clipboard_capture(tx: Option<&mut Tx>) {
        if let Some(tx_ref) = tx {
            tx_ref.read_clipboard(|state: &mut AppState, content: &ClipboardContent, _tx| {
                state.ingest_os_clipboard(content);
            });
        }
    }

    pub(crate) fn ingest_os_clipboard(&mut self, content: &ClipboardContent) {
        self.ingest_os_clipboard_inner(content, true);
    }

    pub(crate) fn ingest_os_clipboard_background(&mut self, content: &ClipboardContent) {
        self.ingest_os_clipboard_inner(content, false);
    }

    pub(crate) fn ingest_os_clipboard_inner(&mut self, content: &ClipboardContent, announce: bool) {
        let entry = if let Some(first_file) = content.files().first() {
            let kind = if route_files(std::slice::from_ref(first_file)) == RingCategory::Images {
                ClipboardKind::ImagePath
            } else {
                ClipboardKind::FilePath
            };
            Some((kind, first_file.display().to_string()))
        } else if let Some(url) = content.url().filter(|u| !u.trim().is_empty()) {
            Some((ClipboardKind::Link, url.to_owned()))
        } else {
            let raw = content.text();
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                None
            } else {
                let kind = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                    ClipboardKind::Link
                } else {
                    ClipboardKind::Text
                };
                Some((kind, raw.to_owned()))
            }
        };

        if let Some((kind, text)) = entry {
            let already_latest = self
                .clipboard
                .entries()
                .first()
                .is_some_and(|e| e.content == text && e.kind == kind);
            if !already_latest {
                self.clipboard.push(kind, text.clone(), unix_now_secs());
                self.persist_clipboard_async();
                if self.active_panel == ActivePanel::Clipboard {
                    self.sync_overlay_size();
                }
            }
            if announce {
                self.toast_message = format!("Captured: {text}");
            }
        }
    }

    pub(crate) fn request_compress_estimate(&mut self, quality: u8) {
        let Some(input) = self.files.first().cloned() else {
            if let Some(tp) = &mut self.tool_params {
                tp.estimating = false;
                tp.estimated_bytes = None;
            }
            return;
        };
        let Some(tp) = &mut self.tool_params else {
            return;
        };
        tp.estimate_seq = tp.estimate_seq.saturating_add(1);
        let seq = tp.estimate_seq;
        tp.estimating = true;

        let inbox = self.estimate_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let res =
                    runering_workers::tools::images::estimate_compressed_size(&input, quality)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((seq, quality, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_estimate_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn drain_estimate_results(&mut self) -> bool {
        let results: Vec<(u64, u8, Result<u64, String>)> = match self.estimate_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        let mut changed = false;
        for (seq, quality, res) in results {
            if let Some(sub) = &mut self.active_sub_ring {
                if sub.in_flight_quality == Some(quality) && seq == sub.estimate_seq {
                    sub.in_flight_quality = None;
                }
                sub.estimate_cache.insert(quality, res.clone());
                changed = true;
            }
            if let Some(tp) = &mut self.tool_params {
                if seq == tp.estimate_seq {
                    tp.estimating = false;
                    tp.estimated_bytes = res.ok();
                    changed = true;
                }
            }
        }
        changed
    }

    pub(crate) fn arm_toast(
        &mut self,
        summary: String,
        primary_output: Option<PathBuf>,
        undo_id: u64,
        tx: Option<&mut Tx>,
    ) {
        self.toast_message = summary.clone();
        self.last_output = primary_output;
        self.active_toast = Some(ActiveToast {
            undo_id,
            message: summary,
            has_output: self.last_output.is_some(),
        });
        let attempt = self.seq.next();
        let due = self.now + 4.5;
        self.toast_attempt = Some((attempt, due));
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(due);
        }
        if !matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
            step_overlay_phase(&mut self.phase, OverlayEvent::FinishExecution { undo_id });
        }
        self.sync_overlay_size();
    }

    pub(crate) fn open_image_crop_studio(
        &mut self,
        idx: usize,
        slice: SliceAction,
        tx: Option<&mut Tx>,
    ) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop an image to crop".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::ImageCrop(ImageCropState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result =
                    runering_workers::tools::images::decode_image_preview_rgba(&input, 580, 300)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::ImagePreview { seq, result });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn open_video_trim_studio(
        &mut self,
        idx: usize,
        slice: SliceAction,
        tx: Option<&mut Tx>,
    ) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop a video to trim".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::VideoTrim(VideoTrimState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let duration = runering_workers::tools::media::probe_media_duration(&input)
                    .map_err(|e| e.to_string());
                let (first_frame, filmstrip) = match &duration {
                    Ok(dur) => {
                        let first = runering_workers::tools::media::extract_video_frame_rgba(
                            &input, 0.0, 580, 240,
                        )
                        .ok();
                        let strip = runering_workers::tools::media::extract_video_filmstrip(
                            &input, *dur, 8,
                        )
                        .unwrap_or_default();
                        (first, strip)
                    }
                    Err(_) => (None, Vec::new()),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::VideoInit {
                        seq,
                        duration,
                        first_frame,
                        filmstrip,
                    });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn open_audio_trim_studio(
        &mut self,
        idx: usize,
        slice: SliceAction,
        tx: Option<&mut Tx>,
    ) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop an audio file to trim".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::AudioTrim(AudioTrimState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result = runering_workers::tools::media::extract_audio_waveform(&input, 72)
                    .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::AudioWaveform { seq, result });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn open_pdf_redact_studio(
        &mut self,
        idx: usize,
        slice: SliceAction,
        tx: Option<&mut Tx>,
    ) {
        let Some(input) = self.files.first().cloned() else {
            self.toast_message = "Drop a PDF to redact".to_owned();
            return;
        };
        self.studio_seq = self.studio_seq.saturating_add(1);
        let seq = self.studio_seq;
        self.studio = Some(StudioState::PdfRedact(PdfRedactState::new(
            seq,
            input.clone(),
            idx,
            slice,
        )));
        self.set_active_panel(ActivePanel::Studio, tx);

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result =
                    runering_workers::tools::pdf::render_pdf_preview_pages(&input, 720, 680)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::PdfPages { seq, result });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn request_video_frame(&mut self, ts: f64, force: bool) {
        let now = self.now;
        let Some(StudioState::VideoTrim(vt)) = &mut self.studio else {
            return;
        };
        if vt.loading || vt.error.is_some() {
            return;
        }
        if vt.frame_in_flight || (!force && (now - vt.last_frame_req_at) < 0.06) {
            vt.pending_frame_ts = Some(ts);
            return;
        }
        vt.pending_frame_ts = None;
        vt.frame_in_flight = true;
        vt.last_frame_req_at = now;
        vt.frame_req_seq = vt.frame_req_seq.saturating_add(1);
        let seq = vt.seq;
        let frame_seq = vt.frame_req_seq;
        let input = vt.input.clone();

        let inbox = self.studio_inbox.clone();
        let handles = self.handles.clone();
        self.workers.submit(
            move || {
                let result =
                    runering_workers::tools::media::extract_video_frame_rgba(&input, ts, 580, 240)
                        .map_err(|e| e.to_string());
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(StudioEvent::VideoFrame {
                        seq,
                        frame_seq,
                        result,
                    });
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_studio_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn handle_studio_crop_drag(&mut self, drag: &Drag) {
        if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
            crop.handle_drag(drag);
        }
    }

    pub(crate) fn handle_studio_timeline_drag(&mut self, drag: &Drag) {
        let mut requested_video_ts = None;
        match &mut self.studio {
            Some(StudioState::VideoTrim(vt)) => {
                if let Some(ts) = vt.timeline.handle_drag(drag) {
                    requested_video_ts = Some((ts, drag.phase == rune::Phase::Up));
                }
            }
            Some(StudioState::AudioTrim(at)) => {
                let _ = at.timeline.handle_drag(drag);
            }
            _ => {}
        }
        if let Some((ts, is_release)) = requested_video_ts {
            self.request_video_frame(ts, is_release);
        }
    }

    pub(crate) fn handle_studio_pdf_drag(&mut self, drag: &Drag) {
        if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
            pdf.handle_drag(drag);
        }
    }

    pub(crate) fn handle_studio_action(&mut self, action: StudioAction, tx: Option<&mut Tx>) {
        match action {
            StudioAction::SetAspect(aspect) => {
                if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
                    crop.set_aspect(aspect);
                }
            }
            StudioAction::PdfPrevPage => {
                if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                    pdf.prev_page();
                }
            }
            StudioAction::PdfNextPage => {
                if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                    pdf.next_page();
                }
            }
            StudioAction::PdfSetStyle(style) => {
                if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                    pdf.set_style(style);
                }
            }
            StudioAction::PdfUndo => {
                if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                    pdf.undo();
                }
            }
            StudioAction::PdfClearPage => {
                if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                    pdf.clear_current_page();
                }
            }
            StudioAction::Cancel => {
                self.studio = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
            StudioAction::Save => {
                let Some(studio) = self.studio.take() else {
                    return;
                };
                self.set_active_panel(ActivePanel::None, tx);
                match studio {
                    StudioState::ImageCrop(crop) => {
                        let (x, y, width, height) =
                            crop.crop.to_original_pixels(crop.orig_w, crop.orig_h);
                        self.submit_slice_job(
                            crop.slice_idx,
                            crop.slice,
                            ToolParams::ImageCrop {
                                x,
                                y,
                                width,
                                height,
                            },
                            None,
                        );
                    }
                    StudioState::VideoTrim(vt) => {
                        let start_secs = vt.timeline.in_secs.max(0.0) as f32;
                        let duration_secs = vt.timeline.selected_duration().max(0.1) as f32;
                        self.submit_slice_job(
                            vt.slice_idx,
                            vt.slice,
                            ToolParams::MediaTrim {
                                start_secs,
                                duration_secs,
                            },
                            None,
                        );
                    }
                    StudioState::AudioTrim(at) => {
                        let start_secs = at.timeline.in_secs.max(0.0) as f32;
                        let duration_secs = at.timeline.selected_duration().max(0.1) as f32;
                        self.submit_slice_job(
                            at.slice_idx,
                            at.slice,
                            ToolParams::MediaTrim {
                                start_secs,
                                duration_secs,
                            },
                            None,
                        );
                    }
                    StudioState::PdfRedact(pdf) => {
                        let redactions = pdf.collect_active_redactions();
                        let style = pdf.style;
                        self.submit_slice_job(
                            pdf.slice_idx,
                            pdf.slice,
                            ToolParams::PdfRedact { redactions, style },
                            None,
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn drain_studio_results(&mut self) -> bool {
        let events: Vec<StudioEvent> = match self.studio_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if events.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut next_frame_ts = None;

        for ev in events {
            match ev {
                StudioEvent::ImagePreview { seq, result } => {
                    if let Some(StudioState::ImageCrop(crop)) = &mut self.studio {
                        if crop.seq == seq {
                            crop.loading = false;
                            match result {
                                Ok((orig_w, orig_h, preview_w, preview_h, rgba)) => {
                                    crop.orig_w = orig_w;
                                    crop.orig_h = orig_h;
                                    crop.preview_w = preview_w;
                                    crop.preview_h = preview_h;
                                    crop.preview_pixels =
                                        Some(Pixels::from_rgba(preview_w, preview_h, rgba));
                                    crop.error = None;
                                }
                                Err(err) => {
                                    crop.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
                StudioEvent::VideoInit {
                    seq,
                    duration,
                    first_frame,
                    filmstrip,
                } => {
                    if let Some(StudioState::VideoTrim(vt)) = &mut self.studio {
                        if vt.seq == seq {
                            vt.loading = false;
                            match duration {
                                Ok(dur) => {
                                    vt.timeline = TimelineRange::new(dur);
                                    vt.error = None;
                                    if let Some((fw, fh, rgba)) = first_frame {
                                        vt.preview_w = fw;
                                        vt.preview_h = fh;
                                        vt.preview_pixels = Some(Pixels::from_rgba(fw, fh, rgba));
                                    }
                                    vt.filmstrip = filmstrip
                                        .into_iter()
                                        .map(|(tw, th, rgba)| Pixels::from_rgba(tw, th, rgba))
                                        .collect();
                                }
                                Err(err) => {
                                    vt.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
                StudioEvent::VideoFrame {
                    seq,
                    frame_seq,
                    result,
                } => {
                    if let Some(StudioState::VideoTrim(vt)) = &mut self.studio {
                        if vt.seq == seq {
                            if frame_seq >= vt.frame_req_seq {
                                vt.frame_in_flight = false;
                            }
                            if let Ok((fw, fh, rgba)) = result {
                                vt.preview_w = fw;
                                vt.preview_h = fh;
                                if let Some(px) = &vt.preview_pixels {
                                    px.set(fw, fh, rgba);
                                } else {
                                    vt.preview_pixels = Some(Pixels::from_rgba(fw, fh, rgba));
                                }
                                changed = true;
                            }
                            if !vt.frame_in_flight {
                                if let Some(ts) = vt.pending_frame_ts.take() {
                                    next_frame_ts = Some(ts);
                                }
                            }
                        }
                    }
                }
                StudioEvent::AudioWaveform { seq, result } => {
                    if let Some(StudioState::AudioTrim(at)) = &mut self.studio {
                        if at.seq == seq {
                            at.loading = false;
                            match result {
                                Ok((dur, peaks)) => {
                                    at.timeline = TimelineRange::new(dur);
                                    at.waveform = peaks;
                                    at.error = None;
                                }
                                Err(err) => {
                                    at.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
                StudioEvent::PdfPages { seq, result } => {
                    if let Some(StudioState::PdfRedact(pdf)) = &mut self.studio {
                        if pdf.seq == seq {
                            match result {
                                Ok(pages) => {
                                    pdf.load_pages(pages);
                                }
                                Err(err) => {
                                    pdf.loading = false;
                                    pdf.error = Some(err);
                                }
                            }
                            changed = true;
                        }
                    }
                }
            }
        }

        if let Some(ts) = next_frame_ts {
            self.request_video_frame(ts, true);
        }
        changed
    }

    pub(crate) fn cancel_dictation_silent(&mut self) {
        if let Some(d) = self.dictation.take() {
            let recorder = d.recorder;
            self.workers.submit(
                move || {
                    recorder.cancel();
                    Ok(JobOutcome {
                        summary: String::new(),
                        primary_output: None,
                        undo_id: None,
                    })
                },
                |_, _| {},
            );
        }
    }

    pub(crate) fn start_dictation(&mut self, tx: Option<&mut Tx>) {
        if let Err(err) = self
            .ai_pack_registry
            .require_installed(AiPackId::TinyAsrSpeech)
        {
            self.toast_only_mode = true;
            self.active_sub_ring = None;
            self.hovered_slice = None;
            self.bloom.set(0.0);
            self.bulge.set(0.0);
            self.arm_toast(format!("Error: {err}"), None, 0, tx);
            return;
        }

        match DictationRecorder::start() {
            Ok(recorder) => {
                self.active_sub_ring = None;
                self.active_toast = None;
                self.toast_attempt = None;
                self.toast_only_mode = false;
                self.hovered_slice = None;
                self.dictation = Some(ActiveDictation {
                    started_at: self.now,
                    transcribing: false,
                    recorder: Arc::new(recorder),
                });
                self.sync_overlay_size();
                if let Some(tx_ref) = tx {
                    tx_ref.wake_at(self.now + 0.25);
                }
            }
            Err(err) => {
                self.toast_only_mode = true;
                self.arm_toast(format!("Error: {err}"), None, 0, tx);
            }
        }
    }

    pub(crate) fn finish_dictation(&mut self, tx: Option<&mut Tx>) {
        let Some(d) = &mut self.dictation else {
            return;
        };
        if d.transcribing {
            return;
        }
        d.transcribing = true;
        let recorder = Arc::clone(&d.recorder);
        let registry = self.ai_pack_registry.clone();
        let inbox = self.job_inbox.clone();
        let copy_inbox = self.clipboard_copy_inbox.clone();
        let handles = self.handles.clone();

        let job_id = self.workers.submit(
            move || {
                let samples = recorder.stop_and_take_pcm();
                let transcript = transcribe_pcm_with_registry(&samples, &registry)?;
                if transcript.trim().is_empty() {
                    return Ok(JobOutcome {
                        summary: "No speech detected".to_owned(),
                        primary_output: None,
                        undo_id: None,
                    });
                }
                let word_count = transcript.split_whitespace().count();
                if let Ok(mut guard) = copy_inbox.lock() {
                    guard.push(transcript);
                }
                Ok(JobOutcome {
                    summary: format!("Copied dictation ({word_count} words)"),
                    primary_output: None,
                    undo_id: None,
                })
            },
            move |id, status| {
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((id, status));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, tx| {
                            state.drain_job_completions(Some(tx));
                        });
                    }
                }
            },
        );

        self.active_jobs.push(ActiveJob {
            id: job_id,
            label: "Dictate".to_owned(),
            started_at: self.now,
            interactive: false,
            is_undo: false,
        });
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(self.now + 0.1);
        }
    }

    pub(crate) fn cancel_dictation(&mut self, tx: Option<&mut Tx>) {
        self.cancel_dictation_silent();
        self.toast_only_mode = false;
        self.category = RingCategory::Starter;
        self.hovered_slice = None;
        self.phase = OverlayPhase::Summoned;
        self.bloom.set(1.0);
        self.bulge.set(0.0);
        self.sync_overlay_size();
        if let Some(tx_ref) = tx {
            tx_ref.wake_at(self.now);
        }
    }

    pub(crate) fn submit_slice_job(
        &mut self,
        _idx: usize,
        slice: SliceAction,
        params: ToolParams,
        tx: Option<&mut Tx>,
    ) {
        // Switching to any tool automatically cancels any active interactive screen-grab tool.
        self.cancel_interactive_tool();

        let interactive = dispatch::is_interactive_screen_tool(&slice.kind);
        let interactive_generation = interactive.then(|| self.interactive_slot.begin_operation());
        self.toast_message = format!("Running {}…", slice.label);

        let inputs = self.files.clone();
        let kind = slice.kind.clone();
        let label = slice.label.clone();
        let undo = self.undo_store.clone();
        let inbox = self.job_inbox.clone();
        let copy_inbox = self.clipboard_copy_inbox.clone();
        let handles = self.handles.clone();
        let interactive_slot = self.interactive_slot.clone();
        let ai_packs = self.ai_pack_registry.clone();

        let job_id = self.workers.submit(
            move || {
                let (outcome, explicit_clipboard) = dispatch::execute_slice_with_clipboard(
                    &kind,
                    &inputs,
                    &params,
                    &undo,
                    &interactive_slot,
                    interactive_generation,
                    &ai_packs,
                )?;
                if let Some(copy_text) = explicit_clipboard
                    .or_else(|| dispatch::clipboard_text_for_outcome(&kind, &inputs, &outcome))
                {
                    if let Ok(mut guard) = copy_inbox.lock() {
                        guard.push(copy_text);
                    }
                }
                Ok(outcome)
            },
            move |id, status| {
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((id, status));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, tx| {
                            state.drain_job_completions(Some(tx));
                        });
                    }
                }
            },
        );

        self.active_jobs.push(ActiveJob {
            id: job_id,
            label,
            started_at: self.now,
            interactive,
            is_undo: false,
        });

        if interactive {
            // Hide the radial overlay cleanly so Wayland screen-grab tools (hyprpicker / hyprshot /
            // slurp) never fight the overlay for pointer focus or obscure what the user is picking.
            self.hovered_slice = None;
            self.active_toast = None;
            self.toast_attempt = None;
            self.phase = OverlayPhase::Hidden;
            self.bloom.set(0.0);
            self.bulge.set(0.0);
            if let Ok(guard) = self.handles.lock() {
                if let Some(ring) = &guard.ring {
                    ring.hide();
                }
            }
        } else {
            self.transition(OverlayEvent::StartExecution(job_id), tx);
        }
    }

    pub(crate) fn trigger_slice(&mut self, idx: usize, tx: Option<&mut Tx>) {
        // Any slice trigger cancels a lingering interactive picker/screenshot tool first.
        self.cancel_interactive_tool();

        // Inside a nested tool sub-ring: clicking an option executes immediately.
        if let Some(sub) = self.active_sub_ring.take() {
            if let (Some(opt_slice), Some(opt)) = (sub.slices.get(idx), sub.options.get(idx)) {
                self.hovered_slice = None;
                self.sync_overlay_size();
                let exec_slice = SliceAction {
                    id: opt_slice.id.clone(),
                    label: format!("{} ({})", sub.title, opt_slice.label),
                    icon: opt_slice.icon.clone(),
                    kind: SliceKind::BuiltIn(sub.tool),
                    hotkey_digit: None,
                };
                self.submit_slice_job(sub.parent_slice_idx, exec_slice, opt.params.clone(), tx);
                return;
            }
            // Invalid index: restore sub-ring cleanly.
            self.active_sub_ring = Some(sub);
            return;
        }

        let Some(slice) = self.active_slices().get(idx).cloned() else {
            return;
        };
        match slice.kind {
            SliceKind::BuiltIn(ToolId::StarterClipboard) => {
                let mut tx = tx;
                let opening = self.active_panel != ActivePanel::Clipboard;
                let next = if opening {
                    ActivePanel::Clipboard
                } else {
                    ActivePanel::None
                };
                self.set_active_panel(next, tx.as_deref_mut());
                if opening {
                    Self::request_os_clipboard_capture(tx);
                }
                return;
            }
            SliceKind::BuiltIn(ToolId::StarterSettings) => {
                let next = if self.active_panel == ActivePanel::Settings {
                    ActivePanel::None
                } else {
                    ActivePanel::Settings
                };
                self.set_active_panel(next, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::StarterDictate) => {
                self.start_dictation(tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::FilePinToShelf) => {
                let files = self.files.clone();
                self.pin_files_to_shelf(&files, tx);
                return;
            }
            SliceKind::BuiltIn(tool @ (ToolId::FileMove | ToolId::FileCopy)) => {
                if let Some(tx_ref) = tx {
                    let title = if tool == ToolId::FileMove {
                        "Move files to folder"
                    } else {
                        "Copy files to folder"
                    };
                    let mut opts = FileDialogOptions::new();
                    opts.title = title.to_owned();
                    opts.directory = self
                        .files
                        .first()
                        .and_then(|p| p.parent())
                        .map(PathBuf::from);
                    let slice_clone = slice.clone();
                    tx_ref.open_folder(
                        opts,
                        move |state: &mut AppState, result, tx| match result {
                            Ok(Some(folder)) => {
                                state.submit_slice_job(
                                    idx,
                                    slice_clone,
                                    ToolParams::FileDest { dest_dir: folder },
                                    Some(tx),
                                );
                            }
                            Ok(None) => {
                                state.toast_message = "Folder selection cancelled".to_owned();
                            }
                            Err(err) => {
                                state.toast_message = format!("Folder dialog failed: {err}");
                            }
                        },
                    );
                    return;
                }
            }
            SliceKind::BuiltIn(ToolId::ImageCrop) => {
                self.open_image_crop_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::VideoTrim) => {
                self.open_video_trim_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::AudioTrim) => {
                self.open_audio_trim_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(ToolId::PdfRedact) => {
                self.open_pdf_redact_studio(idx, slice, tx);
                return;
            }
            SliceKind::BuiltIn(tool) => {
                // Parameterized ring actions open as nested radial sub-rings (no modal dialog!).
                if let Some(sub) = build_sub_ring_for_tool(idx, tool, &slice.label, &self.files) {
                    self.active_sub_ring = Some(sub);
                    self.hovered_slice = None;
                    if matches!(self.phase, OverlayPhase::HoveringSlice(_)) {
                        self.phase = OverlayPhase::Summoned;
                    }
                    self.sync_overlay_size();
                    return;
                }
                // Only freeform text input (FileRename) opens an inline sheet.
                if let Some(default_params) = dispatch::default_params_for_tool(tool, &self.files) {
                    let tp = ToolParamsState::new(idx, tool, slice.label.clone(), default_params);
                    self.tool_params = Some(tp);
                    self.set_active_panel(ActivePanel::ToolParams, tx);
                    return;
                }
            }
            _ => {}
        }

        self.submit_slice_job(idx, slice, ToolParams::Default, tx);
    }

    pub(crate) fn drain_job_completions(&mut self, mut tx: Option<&mut Tx>) -> bool {
        let mut changed = false;
        let pending_copies: Vec<String> = match self.clipboard_copy_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => Vec::new(),
        };
        for text in pending_copies {
            if let Some(tx_ref) = tx.as_deref_mut() {
                tx_ref.copy(text);
            }
            changed = true;
        }

        let completed: Vec<(JobId, JobStatus)> = match self.job_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return changed,
        };
        if completed.is_empty() {
            return changed;
        }
        for (job_id, status) in completed {
            let (was_interactive, was_undo) = self
                .active_jobs
                .iter()
                .find(|j| j.id == job_id)
                .map(|j| (j.interactive, j.is_undo))
                .unwrap_or((false, false));
            self.active_jobs.retain(|j| j.id != job_id);

            match status {
                JobStatus::Running { .. } => {}
                JobStatus::Completed {
                    summary,
                    primary_output,
                    undo_id,
                } => {
                    self.dictation = None;
                    let should_show_toast = was_interactive && self.phase == OverlayPhase::Hidden;
                    if was_undo {
                        // Undo returns cleanly to the ring with a confirmation toast.
                        self.toast_only_mode = false;
                        self.bloom.set(1.0);
                        self.bulge.set(0.0);
                    } else {
                        // Quick-action "Act & Disappear": hide the ring and show only the compact toast pill.
                        self.toast_only_mode = true;
                        self.active_sub_ring = None;
                        self.hovered_slice = None;
                        self.bloom.set(0.0);
                        self.bulge.set(0.0);
                        if should_show_toast {
                            self.phase = OverlayPhase::ToastFeedback(undo_id.unwrap_or(0));
                        }
                    }
                    self.arm_toast(
                        summary,
                        primary_output,
                        undo_id.unwrap_or(0),
                        tx.as_deref_mut(),
                    );
                    if !was_undo && should_show_toast {
                        if let Ok(guard) = self.handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.show();
                                ring.request_keys();
                            }
                        }
                    }
                }
                JobStatus::Failed(err) => {
                    self.dictation = None;
                    if dispatch::is_cancelled_error(&err) {
                        if was_interactive && self.phase == OverlayPhase::Hidden {
                            // User cancelled an interactive tool (Screenshot / Color Picker) -> return to ring.
                            self.toast_only_mode = false;
                            self.phase = OverlayPhase::Summoned;
                            self.hovered_slice = None;
                            self.bloom.set(1.0);
                            self.bulge.set(0.0);
                            self.sync_overlay_size();
                            if let Ok(guard) = self.handles.lock() {
                                if let Some(ring) = &guard.ring {
                                    ring.show();
                                    ring.request_keys();
                                }
                            }
                        }
                        continue;
                    }
                    self.toast_only_mode = !was_undo;
                    if was_interactive && self.phase == OverlayPhase::Hidden {
                        self.phase = OverlayPhase::ToastFeedback(0);
                        self.hovered_slice = None;
                        self.bloom.set(0.0);
                        self.bulge.set(0.0);
                        if let Ok(guard) = self.handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.show();
                                ring.request_keys();
                            }
                        }
                    }
                    self.arm_toast(format!("Error: {err}"), None, 0, tx.as_deref_mut());
                }
            }
        }
        true
    }

    pub(crate) fn handle_toast_action(&mut self, action: ToastAction, mut tx: Option<&mut Tx>) {
        match action {
            ToastAction::Reveal(_) => {
                if let Some(path) = self.last_output.clone() {
                    if let Some(tx_ref) = tx.as_deref_mut() {
                        let _ = tx_ref.reveal_path(&path);
                    }
                    self.toast_message = format!(
                        "Revealed {}",
                        path.file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("output")
                    );
                    // Reveal dismisses the overlay immediately without returning to the ring.
                    self.dismiss(tx);
                    return;
                } else {
                    self.toast_message = "No output file to reveal".to_owned();
                }
                if let Some(toast) = &mut self.active_toast {
                    toast.message = self.toast_message.clone();
                }
            }
            ToastAction::Undo(id) => {
                // Clicking Undo returns cleanly to the ring.
                self.toast_only_mode = false;
                self.bloom.set(1.0);
                self.bulge.set(0.0);
                if id == 0 {
                    self.toast_message = "Nothing to undo".to_owned();
                    self.toast_attempt = None;
                    self.active_toast = None;
                    self.sync_overlay_size();
                    self.transition(OverlayEvent::Summon, tx);
                    return;
                }
                let undo = self.undo_store.clone();
                let inbox = self.job_inbox.clone();
                let handles = self.handles.clone();
                let job_id = self.workers.submit(
                    move || {
                        let report = undo.revert(id)?;
                        let summary = if report.already_missing.is_empty() {
                            format!(
                                "Undid ({} removed, {} restored)",
                                report.deleted_outputs.len(),
                                report.restored_moves.len()
                            )
                        } else {
                            format!("Undid ({} already missing)", report.already_missing.len())
                        };
                        Ok(runering_workers::JobOutcome {
                            summary,
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    move |jid, status| {
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((jid, status));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, tx| {
                                    state.drain_job_completions(Some(tx));
                                });
                            }
                        }
                    },
                );
                self.toast_attempt = None;
                self.active_toast = None;
                self.active_jobs.push(ActiveJob {
                    id: job_id,
                    label: "Undo".to_owned(),
                    started_at: self.now,
                    interactive: false,
                    is_undo: true,
                });
                self.sync_overlay_size();
                self.transition(OverlayEvent::StartExecution(job_id), tx);
            }
        }
    }

    pub(crate) fn handle_clipboard_action(
        &mut self,
        action: ClipboardPanelAction,
        tx: Option<&mut Tx>,
    ) {
        match action {
            ClipboardPanelAction::TogglePin(id) => {
                self.clipboard.toggle_pin(id);
                self.persist_clipboard_async();
            }
            ClipboardPanelAction::Copy(id) => {
                if let Some(entry) = self
                    .clipboard
                    .entries()
                    .iter()
                    .find(|e| e.id == id)
                    .cloned()
                {
                    if let Some(tx_ref) = tx {
                        tx_ref.copy(entry.content.clone());
                    }
                    self.clipboard
                        .push(entry.kind, entry.content.clone(), unix_now_secs());
                    self.persist_clipboard_async();
                    self.toast_message = format!("Copied: {}", entry.content);
                }
            }
            ClipboardPanelAction::ToggleWatch => {
                self.clipboard_watch_enabled = !self.clipboard_watch_enabled;
                if self.clipboard_watch_enabled {
                    self.next_clipboard_poll = 0.0;
                    if let Some(tx_ref) = tx {
                        tx_ref.wake_at(self.now);
                    }
                }
            }
            ClipboardPanelAction::Capture => {
                Self::request_os_clipboard_capture(tx);
            }
            ClipboardPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, tx);
            }
        }
    }

    pub(crate) fn handle_settings_action(
        &mut self,
        action: SettingsPanelAction,
        tx: Option<&mut Tx>,
    ) {
        match action {
            SettingsPanelAction::SelectTab(tab) => {
                self.shortcut_capture = ShortcutCaptureState::Idle;
                self.hovered_position = None;
                self.settings_tab = tab;
                if tab == SettingsTab::AiPacks {
                    self.refresh_ai_pack_statuses();
                }
            }
            SettingsPanelAction::SetStyle(style) => {
                self.look.style = style;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetMaterial(material) => {
                self.look.material = material;
                self.sync_overlay_backdrop();
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetAccent(accent) => {
                self.look.accent = accent;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::SetPosition(position) => {
                self.config.position = position;
                self.sync_overlay_size();
                self.persist_rings_config_async();
            }
            SettingsPanelAction::HoverPosition(position) => {
                self.hovered_position = position;
            }
            SettingsPanelAction::ToggleRecordShortcut => {
                if matches!(
                    self.shortcut_capture,
                    ShortcutCaptureState::Listening { .. }
                ) {
                    self.shortcut_capture = ShortcutCaptureState::Idle;
                } else {
                    self.shortcut_capture = ShortcutCaptureState::Listening {
                        held_mods: Vec::new(),
                        hint: None,
                    };
                    if let Ok(guard) = self.handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.request_keys();
                        }
                    }
                }
            }
            SettingsPanelAction::OpenSliceEditor => {
                self.active_panel = ActivePanel::SliceEditor;
                self.sync_overlay_size();
            }
            SettingsPanelAction::OpenAiPacks => {
                self.refresh_ai_pack_statuses();
                self.active_panel = ActivePanel::AiPacks;
                self.sync_overlay_size();
            }
            SettingsPanelAction::ToggleAutoCheckUpdates => {
                self.config.auto_check_updates = !self.config.auto_check_updates;
                self.persist_rings_config_async();
            }
            SettingsPanelAction::CheckForUpdates => {
                self.start_update_check();
            }
            SettingsPanelAction::InstallUpdate => {
                self.start_update_install();
            }
            SettingsPanelAction::OpenReleaseUrl => {
                if let UpdateUiState::PackageManaged { url, .. } = &self.update_state {
                    self.open_url_async(url.clone());
                } else if let UpdateUiState::Available(rel) = &self.update_state {
                    self.open_url_async(rel.html_url.clone());
                }
            }
            SettingsPanelAction::Close => {
                self.shortcut_capture = ShortcutCaptureState::Idle;
                self.hovered_position = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
        }
    }

    pub(crate) fn start_apply_recorded_shortcut(&mut self, normalized: String) {
        self.shortcut_capture = ShortcutCaptureState::Applying;
        let inbox = self.shortcut_inbox.clone();
        let handles = self.handles.clone();

        self.workers.submit(
            move || {
                let res = apply_system_shortcut(&normalized, None);
                if let Ok(mut guard) = inbox.lock() {
                    guard.push((normalized, res));
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_shortcut_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn drain_shortcut_results(&mut self) -> bool {
        let results: Vec<(String, Result<ShortcutApplyResult, ShortcutError>)> =
            match self.shortcut_inbox.lock() {
                Ok(mut guard) => std::mem::take(&mut *guard),
                Err(_) => return false,
            };
        if results.is_empty() {
            return false;
        }
        for (normalized, res) in results {
            match res {
                Ok(ShortcutApplyResult::AppliedLive) => {
                    self.config.summon_shortcut = normalized;
                    self.persist_rings_config_async();
                    self.shortcut_capture = ShortcutCaptureState::Saved {
                        note: "Applied live".to_owned(),
                    };
                }
                Ok(ShortcutApplyResult::SavedRestartRequired) => {
                    self.config.summon_shortcut = normalized;
                    self.persist_rings_config_async();
                    self.shortcut_capture = ShortcutCaptureState::Saved {
                        note: "Saved · restart to apply".to_owned(),
                    };
                }
                Err(err) => {
                    self.shortcut_capture = ShortcutCaptureState::Conflict(err.to_string());
                }
            }
        }
        true
    }

    pub(crate) fn update_auth_token() -> Option<String> {
        std::env::var("RUNERING_UPDATE_TOKEN")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| {
                std::env::var("GH_TOKEN")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
            })
    }

    pub(crate) fn start_update_check(&mut self) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking | UpdateUiState::Installing { .. }
        ) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        let inbox = self.update_inbox.clone();
        let handles = self.handles.clone();
        let token = Self::update_auth_token();
        let current = env!("CARGO_PKG_VERSION").to_owned();

        self.workers.submit(
            move || {
                let next = match check_for_update(DEFAULT_GITHUB_REPO, &current, token.as_deref()) {
                    Ok(UpdateCheckResult::UpToDate { .. }) => UpdateUiState::UpToDate,
                    Ok(UpdateCheckResult::UpdateAvailable(rel)) => UpdateUiState::Available(rel),
                    Err(err) => UpdateUiState::Error(err.to_string()),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(next);
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_update_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn start_update_install(&mut self) {
        let UpdateUiState::Available(release) = self.update_state.clone() else {
            return;
        };
        self.update_state = UpdateUiState::Installing {
            downloaded: 0,
            total: None,
        };
        let inbox = self.update_inbox.clone();
        let handles = self.handles.clone();
        let token = Self::update_auth_token();

        self.workers.submit(
            move || {
                let progress_inbox = inbox.clone();
                let progress_handles = handles.clone();
                let next = match std::env::current_exe() {
                    Ok(current_exe) => match download_and_apply_update_with_progress(
                        &release,
                        &current_exe,
                        token.as_deref(),
                        move |downloaded, total| {
                            if let Ok(mut guard) = progress_inbox.lock() {
                                guard.push(UpdateUiState::Installing { downloaded, total });
                            }
                            if let Ok(guard) = progress_handles.lock() {
                                if let Some(ring) = &guard.ring {
                                    ring.update(|state, _tx| {
                                        state.drain_update_results();
                                    });
                                }
                            }
                        },
                    ) {
                        Ok(ApplyOutcome::Applied { version, .. }) => {
                            UpdateUiState::Installed { version }
                        }
                        Ok(ApplyOutcome::PackageManaged {
                            version, html_url, ..
                        }) => UpdateUiState::PackageManaged {
                            version,
                            url: html_url,
                        },
                        Err(err) => UpdateUiState::Error(err.to_string()),
                    },
                    Err(err) => UpdateUiState::Error(format!("Cannot locate executable: {err}")),
                };
                if let Ok(mut guard) = inbox.lock() {
                    guard.push(next);
                }
                if let Ok(guard) = handles.lock() {
                    if let Some(ring) = &guard.ring {
                        ring.update(|state, _tx| {
                            state.drain_update_results();
                        });
                    }
                }
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn drain_update_results(&mut self) -> bool {
        let results: Vec<UpdateUiState> = match self.update_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        for state in results {
            self.update_state = state;
        }
        true
    }

    pub(crate) fn refresh_ai_pack_statuses(&mut self) {
        for spec in AiPackRegistry::catalog() {
            if matches!(
                self.ai_pack_statuses.get(&spec.id),
                Some(AiPackUiStatus::Downloading { .. })
            ) {
                continue;
            }
            let status = match self.ai_pack_registry.status(spec.id) {
                AiPackStatus::NotInstalled => AiPackUiStatus::Idle,
                AiPackStatus::Installed { bytes } => AiPackUiStatus::Installed(bytes),
            };
            self.ai_pack_statuses.insert(spec.id, status);
        }
    }

    pub(crate) fn drain_ai_pack_results(&mut self) -> bool {
        let results: Vec<(AiPackId, AiPackUiStatus)> = match self.ai_pack_inbox.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => return false,
        };
        if results.is_empty() {
            return false;
        }
        for (id, status) in results {
            self.ai_pack_statuses.insert(id, status);
        }
        true
    }

    pub(crate) fn handle_ai_packs_action(&mut self, action: AiPacksPanelAction) {
        match action {
            AiPacksPanelAction::Download(id) => {
                if matches!(
                    self.ai_pack_statuses.get(&id),
                    Some(AiPackUiStatus::Downloading { .. })
                ) {
                    return;
                }
                self.ai_pack_statuses.insert(
                    id,
                    AiPackUiStatus::Downloading {
                        downloaded: 0,
                        total: None,
                    },
                );
                let registry = self.ai_pack_registry.clone();
                let inbox = self.ai_pack_inbox.clone();
                let handles = self.handles.clone();
                self.workers.submit(
                    move || {
                        let progress_inbox = inbox.clone();
                        let progress_handles = handles.clone();
                        let next = match registry.download_pack_with_progress(
                            id,
                            move |downloaded, total| {
                                if let Ok(mut guard) = progress_inbox.lock() {
                                    guard.push((
                                        id,
                                        AiPackUiStatus::Downloading { downloaded, total },
                                    ));
                                }
                                if let Ok(guard) = progress_handles.lock() {
                                    if let Some(ring) = &guard.ring {
                                        ring.update(|state, _tx| {
                                            state.drain_ai_pack_results();
                                        });
                                    }
                                }
                            },
                        ) {
                            Ok(path) => {
                                let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                                AiPackUiStatus::Installed(bytes)
                            }
                            Err(err) => AiPackUiStatus::Error(err.to_string()),
                        };
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((id, next));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, _tx| {
                                    state.drain_ai_pack_results();
                                });
                            }
                        }
                        Ok(JobOutcome {
                            summary: String::new(),
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    |_, _| {},
                );
            }
            AiPacksPanelAction::Remove(id) => {
                let registry = self.ai_pack_registry.clone();
                let inbox = self.ai_pack_inbox.clone();
                let handles = self.handles.clone();
                self.workers.submit(
                    move || {
                        let next = match registry.remove_pack(id) {
                            Ok(_) => AiPackUiStatus::Idle,
                            Err(err) => AiPackUiStatus::Error(err.to_string()),
                        };
                        if let Ok(mut guard) = inbox.lock() {
                            guard.push((id, next));
                        }
                        if let Ok(guard) = handles.lock() {
                            if let Some(ring) = &guard.ring {
                                ring.update(|state, _tx| {
                                    state.drain_ai_pack_results();
                                });
                            }
                        }
                        Ok(JobOutcome {
                            summary: String::new(),
                            primary_output: None,
                            undo_id: None,
                        })
                    },
                    |_, _| {},
                );
            }
            AiPacksPanelAction::BackToSettings => {
                self.active_panel = ActivePanel::Settings;
                self.sync_overlay_size();
            }
            AiPacksPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    pub(crate) fn open_url_async(&self, url: String) {
        self.workers.submit(
            move || {
                let opener = if cfg!(target_os = "macos") {
                    "open"
                } else if cfg!(target_os = "windows") {
                    "cmd"
                } else {
                    "xdg-open"
                };
                let mut cmd = std::process::Command::new(opener);
                if cfg!(target_os = "windows") {
                    cmd.args(["/C", "start", "", &url]);
                } else {
                    cmd.arg(&url);
                }
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let _ = cmd.spawn();
                Ok(JobOutcome {
                    summary: String::new(),
                    primary_output: None,
                    undo_id: None,
                })
            },
            |_, _| {},
        );
    }

    pub(crate) fn handle_slice_editor_action(&mut self, action: SliceEditorAction) {
        let cat = self.slice_editor.category;
        match action {
            SliceEditorAction::SelectCategory(next_cat) => {
                self.slice_editor.category = next_cat;
                self.sync_overlay_size();
            }
            SliceEditorAction::MoveUp(idx) => {
                if idx > 0 && self.config.move_slice(cat, idx, idx - 1) {
                    self.persist_rings_config_async();
                }
            }
            SliceEditorAction::MoveDown(idx) => {
                let len = self.config.slices_for(cat).len();
                if idx + 1 < len && self.config.move_slice(cat, idx, idx + 1) {
                    self.persist_rings_config_async();
                }
            }
            SliceEditorAction::Remove(idx) => {
                if self.config.remove_slice(cat, idx) {
                    self.persist_rings_config_async();
                    self.sync_overlay_size();
                }
            }
            SliceEditorAction::SelectIcon(icon_idx) => {
                if icon_idx < SLICE_ICON_PRESETS.len() {
                    self.slice_editor.selected_icon = icon_idx;
                }
            }
            SliceEditorAction::AddAndSave => {
                let label = self.slice_editor.label_edit.text.trim().to_owned();
                let raw_cmd = self.slice_editor.cmd_edit.text.trim().to_owned();
                if label.is_empty() || raw_cmd.is_empty() {
                    self.toast_message = "Enter both label and command".to_owned();
                    return;
                }
                let mut parts = raw_cmd.split_whitespace();
                let Some(cmd) = parts.next().map(str::to_owned) else {
                    return;
                };
                let args: Vec<String> = parts.map(str::to_owned).collect();
                let icon = SLICE_ICON_PRESETS
                    .get(self.slice_editor.selected_icon)
                    .copied()
                    .unwrap_or("terminal")
                    .to_owned();
                let slug: String = label
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect();
                let id = format!("custom-{slug}-{}", self.config.slices_for(cat).len() + 1);
                let slice = SliceAction {
                    id,
                    label: label.clone(),
                    icon,
                    kind: SliceKind::ShellCommand { cmd, args },
                    hotkey_digit: None,
                };
                self.config.add_slice(cat, slice);
                self.slice_editor.label_edit = TextEdit::new("");
                self.slice_editor.cmd_edit = TextEdit::new("");
                self.persist_rings_config_async();
                self.sync_overlay_size();
                self.toast_message = format!("Added slice '{label}'");
            }
            SliceEditorAction::BackToSettings => {
                self.active_panel = ActivePanel::Settings;
                self.sync_overlay_size();
            }
            SliceEditorAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    pub(crate) fn handle_tool_params_action(
        &mut self,
        action: ToolParamsAction,
        tx: Option<&mut Tx>,
    ) {
        match action {
            ToolParamsAction::SetQuality(quality) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageCompress { quality };
                }
                self.request_compress_estimate(quality);
            }
            ToolParamsAction::SetResize(width, height) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageResize { width, height };
                }
            }
            ToolParamsAction::SetImageFormat(target) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::ImageConvert { target };
                }
            }
            ToolParamsAction::SetVideoCrf(crf) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::VideoCompress { crf };
                }
            }
            ToolParamsAction::SetTrimDuration(duration_secs) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::MediaTrim {
                        start_secs: 0.0,
                        duration_secs,
                    };
                }
            }
            ToolParamsAction::SetSpeed(factor) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::MediaSpeed { factor };
                }
            }
            ToolParamsAction::SetAudioFormat(format) => {
                if let Some(tp) = &mut self.tool_params {
                    tp.params = ToolParams::AudioFormat { format };
                }
            }
            ToolParamsAction::Cancel => {
                self.tool_params = None;
                self.set_active_panel(ActivePanel::None, tx);
            }
            ToolParamsAction::Run => {
                let mut tx = tx;
                let Some(tp) = self.tool_params.take() else {
                    self.set_active_panel(ActivePanel::None, tx);
                    return;
                };
                self.set_active_panel(ActivePanel::None, tx.as_deref_mut());
                let params = if tp.tool == ToolId::FileRename {
                    ToolParams::FileRename {
                        new_name: tp.rename_edit.text.clone(),
                    }
                } else {
                    tp.params
                };
                let slice = self
                    .active_slices()
                    .get(tp.slice_idx)
                    .cloned()
                    .unwrap_or_else(|| SliceAction {
                        id: "tool-params-exec".to_owned(),
                        label: tp.label,
                        icon: String::new(),
                        kind: SliceKind::BuiltIn(tp.tool),
                        hotkey_digit: None,
                    });
                self.submit_slice_job(tp.slice_idx, slice, params, tx);
            }
        }
    }

    pub(crate) fn pin_files_to_shelf(&mut self, paths: &[PathBuf], tx: Option<&mut Tx>) {
        let added = self.shelf.pin_files(paths);
        if !added.is_empty() {
            let handles = self.handles.clone();
            crate::features::files::shelf::spawn_shelf_thumbnail_jobs(
                &self.workers,
                &added,
                self.shelf_thumb_inbox.clone(),
                move || {
                    if let Ok(guard) = handles.lock() {
                        if let Some(ring) = &guard.ring {
                            ring.update(|state, _| {
                                state.drain_shelf_thumbnails();
                            });
                        }
                    }
                },
            );
        }

        // In live desktop mode, hand the pinned files to the persistent always-on-top
        // Floating Pin Box overlay and dismiss the radial ring so the user can freely
        // navigate across folders and apps while keeping their pinned files right at hand.
        let pin_dock = self.handles.lock().ok().and_then(|g| g.pin_dock.clone());
        if let Some(dock) = pin_dock {
            let files_vec = paths.to_vec();
            let look = self.look;
            dock.update(move |state, _| {
                state.look = look;
                state.pin_and_show(&files_vec);
            });
            self.dismiss(tx);
            return;
        }

        // Headless / test fallback (no secondary native overlay): open the upgraded Shelf sheet.
        self.set_active_panel(ActivePanel::Shelf, tx);
        self.sync_overlay_size();
    }

    pub(crate) fn drain_shelf_thumbnails(&mut self) -> bool {
        let items: Vec<_> = match self.shelf_thumb_inbox.lock() {
            Ok(mut guard) => guard.drain(..).collect(),
            Err(_) => return false,
        };
        if items.is_empty() {
            return false;
        }
        for (path, w, h, rgba) in items {
            self.shelf
                .set_thumbnail(path, Pixels::from_rgba(w, h, rgba));
        }
        true
    }

    pub(crate) fn handle_shelf_action(&mut self, action: ShelfPanelAction) {
        match action {
            ShelfPanelAction::Expand => {
                self.shelf.expand_now();
                self.sync_overlay_size();
            }
            ShelfPanelAction::Collapse => {
                self.shelf.collapse_now();
                self.sync_overlay_size();
            }
            ShelfPanelAction::ToggleSelect(idx) => {
                self.shelf.toggle_select(idx);
            }
            ShelfPanelAction::SelectAll => {
                self.shelf.select_all();
            }
            ShelfPanelAction::ClearSelection => {
                self.shelf.clear_selection();
            }
            ShelfPanelAction::PrevPage => {
                self.shelf.prev_page();
            }
            ShelfPanelAction::NextPage => {
                self.shelf.next_page();
            }
            ShelfPanelAction::Remove(idx) => {
                self.shelf.remove(idx);
                self.sync_overlay_size();
            }
            ShelfPanelAction::ClearAll => {
                self.shelf.clear();
                self.sync_overlay_size();
            }
            ShelfPanelAction::Close => {
                self.set_active_panel(ActivePanel::None, None);
            }
        }
    }

    pub(crate) fn cycle_style(&mut self) {
        self.look.style = self.look.style.next();
        self.sync_overlay_backdrop();
        self.persist_rings_config_async();
    }

    pub(crate) fn cycle_material(&mut self) {
        self.look.material = self.look.material.next();
        self.sync_overlay_backdrop();
        self.persist_rings_config_async();
    }
}
