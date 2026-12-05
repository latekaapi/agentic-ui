//! Overlay · Add an MCP server (harness docs/90 4.6, concept 4). The host's
//! sheet on Settings › MCP, mocked from the library's own parts before the
//! app builds it (rule 30): the modal panel, labelled fields with a hint
//! under each, the segmented choice between a command and a URL, the line
//! that says where the values go, and Cancel / Add server. Static, like the
//! modal panel card: the app owns the field states and the save.

use aui::data::{button, field, segmented};
use aui::overlay::modal_panel;
use aui::screens::sheet_scrim;
use aui_tokens::{scale, ActiveAui, AuiStyled, TextRole};
use gpui::*;
use gpui_kit::base::{h_flex, v_flex};

/// The sheet's measure: the Skills page's dialogs' width.
const SHEET_W: f32 = 520.0;

/// One labelled field: caption label, the field with its text (`muted`
/// for a placeholder), and an optional caption hint.
fn labelled(id: &'static str, label: &'static str, text: &'static str, hint: Option<&'static str>, focused: bool, cx: &App) -> Div {
    let p = cx.aui().colors;
    let mut column = v_flex()
        .w_full()
        .gap(px(scale::SP_2))
        .child(div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(label))
        .child(field(id, focused, cx).w_full().text_role(TextRole::Body, cx).text_color(p.ink).child(text));
    if let Some(hint) = hint {
        column = column.child(div().text_role(TextRole::Caption, cx).text_color(p.fg_muted).child(hint));
    }
    column
}

/// Builds the card content.
pub fn build(_window: &mut Window, cx: &mut App) -> AnyElement {
    let p = cx.aui().colors;
    let form = v_flex()
        .w_full()
        .gap(px(scale::SP_3))
        .child(div().text_role(TextRole::Title, cx).text_color(p.ink).child("Add an MCP server"))
        .child(labelled("card-mcp-add-name", "Name", "dataforseo", Some("Letters, digits, - and _ · how agents see its tools."), true, cx))
        .child(
            segmented("card-mcp-add-kind", vec![SharedString::from("Command"), SharedString::from("URL")], 0)
                .accessibility_label("How the server runs"),
        )
        .child(labelled("card-mcp-add-command", "Command", "npx -y dataforseo-mcp-server", Some("The program and its arguments, as you would type them."), false, cx))
        .child(labelled(
            "card-mcp-add-env",
            "Environment",
            "DATAFORSEO_USERNAME=me@example.com",
            Some("KEY=value, one per line."),
            false,
            cx,
        ))
        .child(
            div()
                .text_role(TextRole::Caption, cx)
                .text_color(p.fg_muted)
                .child("Values are kept in your Keychain and reach a session only as its own environment, never a file or a command line."),
        )
        .child(
            h_flex()
                .w_full()
                .justify_end()
                .gap(px(scale::SP_2))
                .child(button("card-mcp-add-cancel", "Cancel").accessibility_label("Cancel adding an MCP server").on_click(|_, _, _| {}))
                .child(button("card-mcp-add-save", "Add server").primary().accessibility_label("Add MCP server").on_click(|_, _, _| {})),
        );
    let panel = modal_panel(SHEET_W, cx)
        .id("card-mcp-add")
        .p(px(scale::SP_5))
        .gap(px(scale::SP_3))
        .role(gpui::Role::Dialog)
        .aria_label("Add an MCP server")
        .child(form);
    div().relative().size_full().child(sheet_scrim("card-mcp-add-scrim", panel, None)).into_any_element()
}
