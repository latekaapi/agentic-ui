//! `.dot`: the 7 px status dot — for attention only (harness docs/95 3.2).
//!
//! A session that needs the person draws the warning dot (with the pulse
//! ring when asked); a running one draws the spinner at the dot's size;
//! idle, done and failed draw nothing, in a holder of the same size so
//! rows keep their columns. Failure is said in words by the caller.

use aui_motion::pulse_ring;
use aui_tokens::{ActiveAui, AgentState};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, Pixels, Window};

/// `.dot{width:7px;height:7px}`.
pub(crate) const DOT_SIZE: f32 = 7.0;

/// A status dot. Build with [`status_dot`].
#[derive(IntoElement)]
pub(crate) struct StatusDot {
    id: ElementId,
    state: AgentState,
    pulse: bool,
    phase: Option<f32>,
    size: Pixels,
}

/// A dot in the state's colour.
pub(crate) fn status_dot(id: impl Into<ElementId>, state: AgentState) -> StatusDot {
    StatusDot { id: id.into(), state, pulse: false, phase: None, size: px(DOT_SIZE) }
}

impl StatusDot {
    /// Adds the expanding ring (`.dot.pulse`).
    pub(crate) fn pulse(mut self, pulse: bool) -> Self {
        self.pulse = pulse;
        self
    }

    /// Samples the ring at `phase` instead of mounting the looping
    /// animation: no frame is requested, so the ring only moves when the
    /// caller re-renders (a view on its own timer, pairing this with
    /// [`pulse_phase`](aui_motion::pulse_phase)). Unset: the dot loops as
    /// before.
    pub(crate) fn phase(mut self, phase: f32) -> Self {
        self.phase = Some(phase);
        self
    }

    /// Overrides the diameter (the rail uses 8).
    pub(crate) fn size(mut self, size: impl Into<Pixels>) -> Self {
        self.size = size.into();
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let holder = div().flex_none().size(self.size).flex().items_center().justify_center();
        match self.state {
            AgentState::Waiting => {
                let color = cx.aui().colors.agent_state(self.state);
                let mut ring = pulse_ring(self.id, self.size, color, self.pulse);
                if let Some(phase) = self.phase {
                    ring = ring.phase(phase);
                }
                holder.child(ring)
            }
            AgentState::Running => holder.child(crate::data::spinner(self.id).size(self.size + px(3.0)).muted(cx)),
            AgentState::Idle | AgentState::Done | AgentState::Failed => holder,
        }
    }
}
