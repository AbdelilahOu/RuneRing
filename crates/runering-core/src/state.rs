use serde::{Deserialize, Serialize};

use crate::HitResult;

/// Explicit modal phase of the RuneRing overlay (compatible with `rune::machine`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OverlayPhase {
    #[default]
    Hidden,
    Summoned,
    HoveringSlice(usize),
    DropTargetActive,
    Executing(u64),
    ToastFeedback(u64),
}

/// Pure transition events for [`OverlayPhase`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayEvent {
    Summon,
    PointerHit(HitResult),
    DropHover(bool),
    DropCommitted,
    StartExecution(u64),
    FinishExecution { undo_id: u64 },
    Dismiss,
}

/// Pure state transition function for [`OverlayPhase`].
pub fn step_overlay_phase(phase: &mut OverlayPhase, event: OverlayEvent) {
    *phase = match (*phase, event) {
        (_, OverlayEvent::Dismiss) => OverlayPhase::Hidden,
        (_, OverlayEvent::Summon) => OverlayPhase::Summoned,
        (_, OverlayEvent::DropHover(true)) => OverlayPhase::DropTargetActive,
        (OverlayPhase::DropTargetActive, OverlayEvent::DropHover(false)) => OverlayPhase::Summoned,
        (_, OverlayEvent::DropCommitted) => OverlayPhase::Summoned,
        (
            OverlayPhase::Summoned
            | OverlayPhase::HoveringSlice(_)
            | OverlayPhase::Executing(_)
            | OverlayPhase::ToastFeedback(_),
            OverlayEvent::PointerHit(HitResult::Slice(idx)),
        ) => OverlayPhase::HoveringSlice(idx),
        (
            OverlayPhase::HoveringSlice(_)
            | OverlayPhase::Executing(_)
            | OverlayPhase::ToastFeedback(_),
            OverlayEvent::PointerHit(_),
        ) => OverlayPhase::Summoned,
        (
            OverlayPhase::Summoned
            | OverlayPhase::HoveringSlice(_)
            | OverlayPhase::DropTargetActive
            | OverlayPhase::Executing(_)
            | OverlayPhase::ToastFeedback(_),
            OverlayEvent::StartExecution(job_id),
        ) => OverlayPhase::Executing(job_id),
        (
            OverlayPhase::Summoned
            | OverlayPhase::HoveringSlice(_)
            | OverlayPhase::Executing(_)
            | OverlayPhase::ToastFeedback(_),
            OverlayEvent::FinishExecution { undo_id },
        ) => OverlayPhase::ToastFeedback(undo_id),
        (current, _) => current,
    };
}
