//! The type ladder: one mechanism for every text size.
//!
//! Every size in aui and its hosts resolves through a [`TextRole`]. A role
//! fixes size, whole-pixel line height and weight for the [`Density`] and
//! [`TextSize`] of the theme on the `App`; the face is the role's own (UI or mono) or
//! the caller's via [`AuiStyled::ui`] / [`AuiStyled::mono`]. There is no
//! px-size entry point and no global multiplier: the window rem follows the
//! active Body size only so gpui-kit's own widgets (inputs, editors) match.

use gpui::{px, App, FontWeight, Pixels, Styled};

use crate::density::Density;
use crate::generated::scale;
use crate::theme::ActiveAui;

/// The text size preference (Settings › Appearance › Text size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextSize {
    /// The ladder as designed.
    #[default]
    Default,
    /// Every role one step up the ladder (`TextRole::larger`).
    Large,
}

impl TextSize {
    /// Human-readable name.
    pub fn label(self) -> &'static str {
        match self {
            TextSize::Default => "Default",
            TextSize::Large => "Large",
        }
    }

    /// The value stored in settings (`"default"` / `"large"`).
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn key(self) -> &'static str {
        match self {
            TextSize::Default => "default",
            TextSize::Large => "large",
        }
    }

    /// Parses [`TextSize::key`].
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn parse(s: &str) -> Option<Self> {
        match s {
            "default" => Some(TextSize::Default),
            "large" => Some(TextSize::Large),
            _ => None,
        }
    }
}

/// The named text roles of the design. Each role fixes
/// family, size, whole-pixel line height and weight; colour is applied
/// separately from the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Display: 500, 28/34.
    Display,
    /// Page and dialog titles: 500, 18/26 (compact 16/22).
    Title,
    /// Region titles (header title, pane title): 500, 14/20.
    Subtitle,
    /// All UI text — rows, menus, buttons, settings: 400, 14/20 (compact 13/20).
    Body,
    /// Bylines, descriptions, group labels, footers: 400, 13/18 (compact 12/16).
    Caption,
    /// Counts, kbd, timestamps: 400, 12/16 (compact 11/14).
    Micro,
    /// Code and terminals: Geist Mono 400, 13/20.
    Mono,
    /// Transcript prose, the user bubble, composer text: 400, 15/24 (compact 14/21).
    Read,
    /// Code in the transcript: Geist Mono 400, 13/21 (compact 12.5/19).
    ReadMono,
    /// Markdown h1 in reading context: 600, 20/28 (compact 18.5/26).
    H1,
    /// Markdown h2: 600, 17.5/26 (compact 16.5/24).
    H2,
    /// Markdown h3: 600, 16/24 (compact 15/22).
    H3,
}

/// A resolved role: what [`TextRole::spec_in`] returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeSpec {
    /// Font family.
    pub family: &'static str,
    /// Size in px.
    pub size: f32,
    /// Line height in whole px.
    pub line_height: f32,
    /// Weight.
    pub weight: FontWeight,
}

impl TextRole {
    /// Every role, largest first (for the gallery and the histogram test).
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) const ALL: [TextRole; 12] = [
        TextRole::Display,
        TextRole::H1,
        TextRole::H2,
        TextRole::Title,
        TextRole::H3,
        TextRole::Read,
        TextRole::Subtitle,
        TextRole::Body,
        TextRole::ReadMono,
        TextRole::Caption,
        TextRole::Mono,
        TextRole::Micro,
    ];

    /// The role whose size and line height this role borrows at
    /// [`TextSize::Large`]: one step up the ladder. Display and H1 are the
    /// top and stay.
    pub(crate) fn larger(self) -> TextRole {
        match self {
            TextRole::Micro => TextRole::Caption,
            TextRole::Caption => TextRole::Body,
            // H3 is 16, the step Body took when Read was 16 too.
            TextRole::Body | TextRole::Subtitle => TextRole::H3,
            TextRole::Mono => TextRole::ReadMono,
            TextRole::ReadMono => TextRole::Body,
            TextRole::Read => TextRole::H2,
            TextRole::H3 => TextRole::Title,
            TextRole::Title => TextRole::H1,
            TextRole::H2 => TextRole::H1,
            TextRole::H1 => TextRole::H1,
            TextRole::Display => TextRole::Display,
        }
    }

    /// The role at `density`, default text size.
    fn base(self, density: Density) -> TypeSpec {
        let c = density == Density::Compact;
        let pick = |fs: f32, lh: f32, fs_c: f32, lh_c: f32| if c { (fs_c, lh_c) } else { (fs, lh) };
        let (family, (size, line_height), weight) = match self {
            TextRole::Display => (
                scale::FONT_UI,
                pick(scale::T_DISPLAY_FS, scale::T_DISPLAY_LH, scale::T_DISPLAY_FS_C, scale::T_DISPLAY_LH_C),
                FontWeight::MEDIUM,
            ),
            TextRole::Title => (
                scale::FONT_UI,
                pick(scale::T_TITLE_FS, scale::T_TITLE_LH, scale::T_TITLE_FS_C, scale::T_TITLE_LH_C),
                FontWeight::MEDIUM,
            ),
            TextRole::Subtitle => (
                scale::FONT_UI,
                pick(scale::T_SUBTITLE_FS, scale::T_SUBTITLE_LH, scale::T_SUBTITLE_FS_C, scale::T_SUBTITLE_LH_C),
                FontWeight::MEDIUM,
            ),
            TextRole::Body => (
                scale::FONT_UI,
                pick(scale::T_BODY_FS, scale::T_BODY_LH, scale::T_BODY_FS_C, scale::T_BODY_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::Caption => (
                scale::FONT_UI,
                pick(scale::T_CAPTION_FS, scale::T_CAPTION_LH, scale::T_CAPTION_FS_C, scale::T_CAPTION_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::Micro => (
                scale::FONT_UI,
                pick(scale::T_MICRO_FS, scale::T_MICRO_LH, scale::T_MICRO_FS_C, scale::T_MICRO_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::Mono => (
                scale::FONT_MONO,
                pick(scale::T_MONO_FS, scale::T_MONO_LH, scale::T_MONO_FS_C, scale::T_MONO_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::Read => (
                scale::FONT_UI,
                pick(scale::T_READ_FS, scale::T_READ_LH, scale::T_READ_FS_C, scale::T_READ_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::ReadMono => (
                scale::FONT_MONO,
                pick(scale::T_READ_MONO_FS, scale::T_READ_MONO_LH, scale::T_READ_MONO_FS_C, scale::T_READ_MONO_LH_C),
                FontWeight::NORMAL,
            ),
            TextRole::H1 => (
                scale::FONT_UI,
                pick(scale::T_H1_FS, scale::T_H1_LH, scale::T_H1_FS_C, scale::T_H1_LH_C),
                FontWeight::SEMIBOLD,
            ),
            TextRole::H2 => (
                scale::FONT_UI,
                pick(scale::T_H2_FS, scale::T_H2_LH, scale::T_H2_FS_C, scale::T_H2_LH_C),
                FontWeight::SEMIBOLD,
            ),
            TextRole::H3 => (
                scale::FONT_UI,
                pick(scale::T_H3_FS, scale::T_H3_LH, scale::T_H3_FS_C, scale::T_H3_LH_C),
                FontWeight::SEMIBOLD,
            ),
        };
        TypeSpec { family, size, line_height, weight }
    }

    /// The role at `density` and `text_size`. Large keeps the role's face
    /// and weight and takes the size of `TextRole::larger`, with the
    /// taller of the two line heights.
    pub fn spec_in(self, density: Density, text_size: TextSize) -> TypeSpec {
        let own = self.base(density);
        match text_size {
            TextSize::Default => own,
            TextSize::Large => {
                let up = self.larger().base(density);
                TypeSpec { size: up.size, line_height: own.line_height.max(up.line_height), ..own }
            }
        }
    }

    /// The role at the density and text size of `cx`'s theme.
    pub fn spec(self, cx: &App) -> TypeSpec {
        let theme = cx.aui();
        self.spec_in(theme.density, theme.text_size)
    }

    /// The role's size at the density and text size of `cx`'s theme.
    pub fn size(self, cx: &App) -> Pixels {
        px(self.spec(cx).size)
    }

    /// The role's line height at the density and text size of `cx`'s theme.
    pub fn line_height(self, cx: &App) -> Pixels {
        px(self.spec(cx).line_height)
    }
}

/// Fluent helpers for applying the type ladder. Every one takes a
/// [`TextRole`]; there is no pixel-size entry point.
pub trait AuiStyled: Styled + Sized {
    /// The role's family, size, line height and weight at the density and
    /// text size of `cx`'s theme.
    fn text_role(self, role: TextRole, cx: &App) -> Self {
        let s = role.spec(cx);
        self.font_family(s.family).text_size(px(s.size)).line_height(px(s.line_height)).font_weight(s.weight)
    }

    /// The UI face at the role's size and line height; the weight is the
    /// caller's.
    fn ui(self, role: TextRole, cx: &App) -> Self {
        let s = role.spec(cx);
        self.font_family(scale::FONT_UI).text_size(px(s.size)).line_height(px(s.line_height))
    }

    /// The mono face at the role's size and line height; the weight is the
    /// caller's.
    fn mono(self, role: TextRole, cx: &App) -> Self {
        let s = role.spec(cx);
        self.font_family(scale::FONT_MONO).text_size(px(s.size)).line_height(px(s.line_height))
    }

    /// The role's size alone (face and line height inherited).
    fn role_size(self, role: TextRole, cx: &App) -> Self {
        self.text_size(role.size(cx))
    }

    /// Weight 500.
    fn medium(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }

    /// Weight 600.
    fn semibold(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
}

impl<T: Styled> AuiStyled for T {}

#[cfg(test)]
mod tests {
    use super::*;

    fn sizes(density: Density, text_size: TextSize) -> Vec<f32> {
        let mut v: Vec<f32> = TextRole::ALL.iter().map(|r| r.spec_in(density, text_size).size).collect();
        v.sort_by(f32::total_cmp);
        v.dedup();
        v
    }

    #[test]
    fn ladder_matches_docs_83() {
        let c = Density::Comfortable;
        let d = TextSize::Default;
        let at = |r: TextRole| {
            let s = r.spec_in(c, d);
            (s.size, s.line_height)
        };
        assert_eq!(at(TextRole::Display), (28.0, 34.0));
        assert_eq!(at(TextRole::Title), (18.0, 26.0));
        assert_eq!(at(TextRole::Subtitle), (14.0, 20.0));
        assert_eq!(at(TextRole::Body), (14.0, 20.0));
        assert_eq!(at(TextRole::Caption), (13.0, 18.0));
        assert_eq!(at(TextRole::Micro), (12.0, 16.0));
        assert_eq!(at(TextRole::Mono), (13.0, 20.0));
        // The reading scale of 18 Dec 2026 (owner: 16 / 26 read as jarring).
        assert_eq!(at(TextRole::Read), (15.0, 24.0));
        assert_eq!(at(TextRole::ReadMono), (13.0, 21.0));
        assert_eq!((at(TextRole::H1), at(TextRole::H2), at(TextRole::H3)), ((20.0, 28.0), (17.5, 26.0), (16.0, 24.0)));
        // No semibold in chrome; headings in reading context only.
        assert_eq!(TextRole::Title.spec_in(c, d).weight, FontWeight::MEDIUM);
        assert_eq!(TextRole::Micro.spec_in(c, d).weight, FontWeight::NORMAL);
    }

    #[test]
    fn compact_is_the_type_before_task_2_10() {
        let at = |r: TextRole| r.spec_in(Density::Compact, TextSize::Default).size;
        assert_eq!((at(TextRole::Title), at(TextRole::Body), at(TextRole::Caption), at(TextRole::Micro)), (16.0, 13.0, 12.0, 11.0));
        assert_eq!((at(TextRole::Mono), at(TextRole::Read), at(TextRole::ReadMono)), (13.0, 14.0, 12.5));
        assert_eq!((at(TextRole::H1), at(TextRole::H2), at(TextRole::H3)), (18.5, 16.5, 15.0));
    }

    #[test]
    fn at_most_nine_sizes_per_density() {
        // Display is the gallery's; no production site resolves to it, so
        // the app's ladder is the other eleven roles.
        for density in [Density::Comfortable, Density::Compact] {
            let all = sizes(density, TextSize::Default);
            let app: Vec<f32> = all.iter().copied().filter(|s| *s != scale::T_DISPLAY_FS).collect();
            assert!(app.len() <= 9, "{density:?}: {app:?}");
        }
    }

    #[test]
    fn large_is_one_step_up() {
        let l = |r: TextRole| r.spec_in(Density::Comfortable, TextSize::Large);
        assert_eq!(l(TextRole::Body).size, 16.0);
        assert_eq!(l(TextRole::Caption).size, 14.0);
        assert_eq!(l(TextRole::Micro).size, 13.0);
        assert_eq!(l(TextRole::Read).size, 17.5);
        assert_eq!(l(TextRole::Mono).family, scale::FONT_MONO);
        // Every role grows or is already the top.
        for r in TextRole::ALL {
            let d = r.spec_in(Density::Comfortable, TextSize::Default);
            assert!(l(r).size >= d.size && l(r).line_height >= d.line_height, "{r:?}");
        }
        assert_eq!(TextSize::parse(TextSize::Large.key()), Some(TextSize::Large));
    }
}
