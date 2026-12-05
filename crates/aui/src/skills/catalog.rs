//! One catalog row per skill across providers (harness docs/85 16.2, W8):
//! the skill's name and description, where it lives, and a switch per
//! provider that sees it — each provider's own switch, so one can be off
//! for Codex and on for Claude Code. A provider that loads no skill folder
//! reads "pasted" instead of a switch: the skill reaches it as text. A
//! provider that cannot see the skill reads "not seen", its reason on the
//! row (harness docs/90 4.5); a provider's own built-in reads "built in",
//! with no switch.

use std::rc::Rc;

use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::{div, prelude::*, px, App, ElementId, IntoElement, SharedString, Window};
use gpui_kit::base::{h_flex, v_flex};

use crate::data::{record_ax_label, switch, SwitchIntent};
use crate::interact::paint::{PaintStates, StatePaint};

/// How one provider sees the skill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogReach {
    /// It loads the skill itself; `on` is its switch.
    Loads {
        /// Its switch.
        on: bool,
    },
    /// It loads no skill folder: the `/` menu pastes the skill in.
    Pasted,
    /// It cannot see the skill; `reason` says why, in its own words.
    NotSeen {
        /// Why, one sentence (drawn under the description).
        reason: SharedString,
    },
    /// The provider's own built-in skill: listed, never switched.
    BuiltIn,
}

/// One provider on a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogProvider {
    /// The provider's wire id (what the row's intent reports).
    pub id: SharedString,
    /// Its name, as its own badge says it.
    pub name: SharedString,
    /// How it sees the skill.
    pub reach: CatalogReach,
}

/// One skill's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogRowModel {
    /// The skill's key (what the row's intent reports).
    pub id: SharedString,
    /// Its name.
    pub name: SharedString,
    /// Its description, or "".
    pub description: SharedString,
    /// Where it lives (`~/.agents/skills`).
    pub place: SharedString,
    /// The providers, in order.
    pub providers: Vec<CatalogProvider>,
}

/// What a row asks for: switch `provider` `on` for the skill `skill`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogIntent {
    /// The row's id.
    pub(crate) skill: SharedString,
    /// The provider's id.
    pub provider: SharedString,
    /// On or off.
    pub on: bool,
}

/// The row's "not seen" reasons, each once, in provider order.
pub(crate) fn not_seen_reasons(providers: &[CatalogProvider]) -> Vec<SharedString> {
    let mut out: Vec<SharedString> = Vec::new();
    for provider in providers {
        if let CatalogReach::NotSeen { reason } = &provider.reach {
            if !out.contains(reason) {
                out.push(reason.clone());
            }
        }
    }
    out
}

type RemoveHandler = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;

/// The least room the name and description take before the providers move
/// under them (the page's list beside an open skill).
const WORDS_MIN: f32 = 220.0;

type Handler = Rc<dyn Fn(CatalogIntent, &mut Window, &mut App)>;

/// The row. Build with [`catalog_row`].
#[derive(IntoElement)]
pub struct CatalogRow {
    model: CatalogRowModel,
    on_intent: Option<Handler>,
    on_remove: Option<RemoveHandler>,
}

/// A row for `model`.
pub fn catalog_row(model: CatalogRowModel) -> CatalogRow {
    CatalogRow { model, on_intent: None, on_remove: None }
}

impl CatalogRow {
    /// What a switch asks for.
    pub fn on_intent(mut self, f: impl Fn(CatalogIntent, &mut Window, &mut App) + 'static) -> Self {
        self.on_intent = Some(Rc::new(f));
        self
    }

    /// Offer "Remove…" beside the skill's place; `f` is given the row's id.
    /// For a skill in a folder the host may take it out of.
    pub fn on_remove(mut self, f: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_remove = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CatalogRow {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.aui().colors;
        let m = self.model;
        let mut reach = h_flex().min_w_0().flex_wrap().gap(px(scale::SP_4)).items_center();
        for provider in &m.providers {
            let cell = h_flex().gap(px(scale::SP_2)).items_center().child(div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(provider.name.clone()));
            let cell = match &provider.reach {
                CatalogReach::Loads { on } => {
                    let on = *on;
                    let label = format!("{} for {}", m.name, provider.name);
                    record_ax_label(&label);
                    let handler = self.on_intent.clone();
                    let (skill, id) = (m.id.clone(), provider.id.clone());
                    cell.child(
                        switch(ElementId::Name(SharedString::from(format!("catalog-{}-{}", m.id, provider.id))), on, false)
                            .accessibility_label(label)
                            .on_intent(move |SwitchIntent::Toggle, w, cx| {
                                if let Some(h) = handler.as_ref() {
                                    h(CatalogIntent { skill: skill.clone(), provider: id.clone(), on: !on }, w, cx);
                                }
                            }),
                    )
                }
                CatalogReach::Pasted => cell.child(div().text_role(TextRole::Caption, cx).text_color(p.ink_4).child("pasted")),
                CatalogReach::NotSeen { reason } => {
                    let label = format!("{} not seen by {}. {}", m.name, provider.name, reason);
                    record_ax_label(&label);
                    cell.child(
                        div()
                            .id(ElementId::Name(SharedString::from(format!("catalog-{}-{}-not-seen", m.id, provider.id))))
                            .role(gpui::Role::Label)
                            .aria_label(label)
                            .text_role(TextRole::Caption, cx)
                            .text_color(p.ink_4)
                            .child("not seen"),
                    )
                }
                CatalogReach::BuiltIn => cell.child(div().text_role(TextRole::Caption, cx).text_color(p.ink_4).child("built in")),
            };
            reach = reach.child(cell);
        }
        let remove = self.on_remove.map(|handler| {
            let label = format!("Remove {}", m.name);
            record_ax_label(&label);
            let skill = m.id.clone();
            div()
                .id(ElementId::Name(SharedString::from(format!("catalog-{}-remove", m.id))))
                .role(gpui::Role::Button)
                .aria_label(label)
                .flex_none()
                .cursor_pointer()
                .text_role(TextRole::Micro, cx)
                .underline()
                .paint_states(StatePaint::new().tint(false).ink(p.ink_4, p.ink), &p)
                .on_click(move |_, w, cx| handler(skill.clone(), w, cx))
                .child("Remove…")
        });
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_x(px(scale::SP_4))
            .gap_y(px(scale::SP_2))
            .py(px(scale::SP_3))
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(WORDS_MIN))
                    .gap(px(scale::SP_1))
                    .child(h_flex().gap(px(scale::SP_2)).items_center().child(div().text_role(TextRole::Body, cx).text_color(p.ink).child(m.name.clone())).child(div().text_role(TextRole::Micro, cx).text_color(p.ink_4).child(m.place.clone())).children(remove))
                    .when(!m.description.is_empty(), |d| d.child(div().truncate().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(m.description.clone())))
                    .children(not_seen_reasons(&m.providers).into_iter().map(|reason| div().text_role(TextRole::Micro, cx).text_color(p.ink_4).child(reason))),
            )
            .child(reach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// harness docs/90 4.5: a reason two providers share is drawn once.
    #[test]
    fn each_not_seen_reason_is_drawn_once() {
        let prov = |id: &str, reach: CatalogReach| CatalogProvider { id: id.to_owned().into(), name: id.to_owned().into(), reach };
        let why = |text: &str| CatalogReach::NotSeen { reason: text.to_owned().into() };
        let providers = vec![prov("claude-code", why("Built into Codex.")), prov("codex", CatalogReach::BuiltIn), prov("muse", why("Built into Codex.")), prov("acp", why("Other."))];
        assert_eq!(not_seen_reasons(&providers), vec![SharedString::from("Built into Codex."), SharedString::from("Other.")]);
        assert!(not_seen_reasons(&[prov("codex", CatalogReach::Loads { on: true }), prov("muse", CatalogReach::Pasted)]).is_empty());
    }
}
