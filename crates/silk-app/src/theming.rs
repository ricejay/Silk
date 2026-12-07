use eframe::egui::style::{Selection, TextCursorStyle, WidgetVisuals, Widgets};
use eframe::egui::{
    self, Button, Color32, Context, CornerRadius, Painter, Rect, Response, RichText, Stroke,
    StrokeKind, Ui, Visuals,
};
use silk_theme::{Color, Theme, UiColors};

const CORNER_RADIUS: u8 = 8;
/// Radius of the accent dot (the active choice in a menu, unsaved changes on a tab).
pub const DOT_RADIUS: f32 = 3.0;
const FOCUS_RING_WIDTH: f32 = 1.5;
const STROKE_WIDTH: f32 = 1.0;
const CURSOR_WIDTH: f32 = 2.0;
const BLACK: Color = Color::hex(0x000000);
const WHITE: Color = Color::hex(0xFFFFFF);

pub fn color32(color: Color) -> Color32 {
    Color32::from_rgb(color.r, color.g, color.b)
}

/// The keyboard focus ring: a 1.5 px accent outline (DESIGN.md section 3).
pub fn paint_focus_ring(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    theme: &Theme,
    kind: StrokeKind,
) {
    let ring = Stroke::new(FOCUS_RING_WIDTH, color32(theme.ui.accent));
    painter.rect_stroke(rect, CornerRadius::same(radius), ring, kind);
}

/// Draws the focus ring just outside a button, so it shows on filled
/// buttons too. Returns the response for chaining.
pub fn ring(theme: &Theme, response: Response) -> Response {
    if response.has_focus() {
        paint_focus_ring(
            &response.ctx.layer_painter(response.layer_id),
            response.rect.expand(1.0),
            5,
            theme,
            StrokeKind::Outside,
        );
    }
    response
}

pub fn blend(from: Color32, to: Color32, amount: f32) -> Color32 {
    let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}

/// A call-to-action button: accent fill with text chosen for contrast in
/// every state.
pub fn primary_button(ui: &mut Ui, theme: &Theme, label: &str) -> Response {
    let colors = &theme.ui;
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut widgets.inactive, colors.accent),
            (&mut widgets.hovered, colors.accent_hover),
            (&mut widgets.active, colors.accent_pressed),
        ] {
            state.weak_bg_fill = color32(fill);
            state.bg_fill = color32(fill);
            state.bg_stroke = stroke(fill);
        }
        let text = RichText::new(label).color(color32(colors.accent_text));
        let button = ui.add(Button::new(text));
        ring(theme, button)
    })
    .inner
}

/// A button that confirms something destructive: the theme's error color,
/// with the window background as text so it stays legible in every theme.
pub fn danger_button(ui: &mut Ui, theme: &Theme, label: &str) -> Response {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        let [resting, hovered, pressed] = danger_fills(theme);
        for (state, fill) in [
            (&mut widgets.inactive, resting),
            (&mut widgets.hovered, hovered),
            (&mut widgets.active, pressed),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.bg_stroke = Stroke::new(STROKE_WIDTH, fill);
        }
        let text = RichText::new(label).color(color32(theme.ui.background));
        let button = ui.add(Button::new(text));
        ring(theme, button)
    })
    .inner
}

/// Resting, hovered and pressed fills. Hover and press move toward the text
/// color, like the theme's own hover tokens, which keeps the text legible.
fn danger_fills(theme: &Theme) -> [Color32; 3] {
    let error = color32(theme.status.error);
    let text = color32(theme.ui.text);
    [error, blend(error, text, 0.12), blend(error, text, 0.22)]
}

pub fn apply(ctx: &Context, theme: &Theme) {
    let base = base_theme(&theme.ui);
    ctx.set_theme(base);
    ctx.style_mut_of(base, |style| style.visuals = visuals(base, theme));
}

fn base_theme(ui: &UiColors) -> egui::Theme {
    if is_dark(ui.background) {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    }
}

fn is_dark(background: Color) -> bool {
    background.contrast_ratio(WHITE) > background.contrast_ratio(BLACK)
}

fn stroke(color: Color) -> Stroke {
    Stroke::new(STROKE_WIDTH, color32(color))
}

fn visuals(base: egui::Theme, theme: &Theme) -> Visuals {
    let ui = &theme.ui;
    let defaults = base.default_visuals();
    let corner_radius = CornerRadius::same(CORNER_RADIUS);
    Visuals {
        panel_fill: color32(ui.panel),
        window_fill: color32(ui.elevated),
        window_stroke: stroke(ui.border),
        window_corner_radius: corner_radius,
        menu_corner_radius: corner_radius,
        extreme_bg_color: color32(ui.background),
        faint_bg_color: color32(ui.line_highlight),
        code_bg_color: color32(ui.line_highlight),
        hyperlink_color: color32(ui.accent),
        error_fg_color: color32(theme.status.error),
        warn_fg_color: color32(theme.status.warning),
        weak_text_color: Some(color32(ui.text_muted)),
        selection: Selection {
            bg_fill: color32(ui.selection),
            stroke: stroke(ui.accent),
        },
        text_cursor: TextCursorStyle {
            stroke: Stroke::new(CURSOR_WIDTH, color32(ui.cursor)),
            ..defaults.text_cursor
        },
        widgets: widgets(defaults.widgets, ui),
        ..defaults
    }
}

fn widgets(defaults: Widgets, ui: &UiColors) -> Widgets {
    let style = |base: WidgetVisuals, fill: Color, outline: Color| WidgetVisuals {
        bg_fill: color32(fill),
        weak_bg_fill: color32(fill),
        bg_stroke: stroke(outline),
        corner_radius: CornerRadius::same(CORNER_RADIUS),
        fg_stroke: stroke(ui.text),
        ..base
    };
    Widgets {
        noninteractive: style(defaults.noninteractive, ui.panel, ui.border),
        inactive: style(defaults.inactive, ui.panel, ui.panel),
        hovered: style(defaults.hovered, ui.hover, ui.border),
        active: style(defaults.active, ui.active, ui.accent),
        open: style(defaults.open, ui.elevated, ui.border),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied_visuals(theme: &Theme) -> (egui::Theme, Visuals) {
        let ctx = Context::default();
        apply(&ctx, theme);
        let active = ctx.theme();
        (active, ctx.style_of(active).visuals.clone())
    }

    #[test]
    fn the_danger_button_stays_legible_in_every_state_and_theme() {
        for theme in Theme::builtins() {
            for fill in danger_fills(&theme) {
                let fill = Color::rgb(fill.r(), fill.g(), fill.b());
                let ratio = theme.ui.background.contrast_ratio(fill);
                assert!(ratio >= 4.5, "{}: {ratio:.2}", theme.name);
            }
        }
    }

    #[test]
    fn base_follows_background_brightness() {
        assert_eq!(base_theme(&Theme::dark().ui), egui::Theme::Dark);
        assert_eq!(base_theme(&Theme::light().ui), egui::Theme::Light);
    }

    #[test]
    fn the_matching_egui_theme_becomes_active() {
        assert_eq!(applied_visuals(&Theme::dark()).0, egui::Theme::Dark);
        assert_eq!(applied_visuals(&Theme::light()).0, egui::Theme::Light);
    }

    #[test]
    fn surfaces_and_accents_come_from_the_theme() {
        for theme in [Theme::dark(), Theme::light()] {
            let (_, visuals) = applied_visuals(&theme);
            assert_eq!(visuals.panel_fill, color32(theme.ui.panel));
            assert_eq!(visuals.extreme_bg_color, color32(theme.ui.background));
            assert_eq!(visuals.selection.bg_fill, color32(theme.ui.selection));
            assert_eq!(visuals.text_cursor.stroke.color, color32(theme.ui.cursor));
            assert_eq!(visuals.weak_text_color, Some(color32(theme.ui.text_muted)));
        }
    }

    #[test]
    fn every_widget_state_uses_the_theme_text_color() {
        let (_, visuals) = applied_visuals(&Theme::dark());
        let text = color32(Theme::dark().ui.text);
        let widgets = &visuals.widgets;
        for state in [
            widgets.noninteractive,
            widgets.inactive,
            widgets.hovered,
            widgets.active,
            widgets.open,
        ] {
            assert_eq!(state.fg_stroke.color, text);
        }
    }

    #[test]
    fn floating_surfaces_focus_and_status_use_their_own_tokens() {
        for theme in [Theme::mocha_dark(), Theme::mocha_light()] {
            let (_, visuals) = applied_visuals(&theme);
            assert_eq!(visuals.window_fill, color32(theme.ui.elevated));
            assert_eq!(visuals.selection.stroke.color, color32(theme.ui.accent));
            assert_eq!(visuals.error_fg_color, color32(theme.status.error));
            assert_eq!(visuals.warn_fg_color, color32(theme.status.warning));
            assert_eq!(visuals.widgets.hovered.bg_fill, color32(theme.ui.hover));
        }
    }

    #[test]
    fn obsidian_themes_apply_their_tokens_and_pick_the_matching_base() {
        for (theme, base) in [
            (Theme::obsidian_dark(), egui::Theme::Dark),
            (Theme::obsidian_light(), egui::Theme::Light),
        ] {
            let (active, visuals) = applied_visuals(&theme);
            assert_eq!(active, base);
            assert_eq!(visuals.panel_fill, color32(theme.ui.panel));
            assert_eq!(visuals.window_fill, color32(theme.ui.elevated));
            assert_eq!(visuals.extreme_bg_color, color32(theme.ui.background));
            assert_eq!(visuals.selection.bg_fill, color32(theme.ui.selection));
            assert_eq!(visuals.selection.stroke.color, color32(theme.ui.accent));
            assert_eq!(visuals.text_cursor.stroke.color, color32(theme.ui.cursor));
            assert_eq!(visuals.widgets.hovered.bg_fill, color32(theme.ui.hover));
            assert_eq!(visuals.error_fg_color, color32(theme.status.error));
            assert_eq!(visuals.warn_fg_color, color32(theme.status.warning));
        }
    }

    #[test]
    fn switching_between_dark_and_light_restyles_one_context() {
        let ctx = Context::default();
        for theme in [
            Theme::obsidian_dark(),
            Theme::obsidian_light(),
            Theme::mocha_dark(),
            Theme::obsidian_dark(),
        ] {
            apply(&ctx, &theme);
            let visuals = ctx.style_of(ctx.theme()).visuals.clone();
            assert_eq!(visuals.panel_fill, color32(theme.ui.panel));
            assert_eq!(visuals.extreme_bg_color, color32(theme.ui.background));
        }
    }

    #[test]
    fn the_focus_ring_is_a_one_and_a_half_pixel_accent_outline() {
        use eframe::egui::{Shape, vec2};
        let theme = Theme::mocha_dark();
        let ctx = Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(100.0, 100.0))),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            let rect = Rect::from_min_size(egui::Pos2::new(10.0, 10.0), vec2(40.0, 20.0));
            paint_focus_ring(ui.painter(), rect, 4, &theme, StrokeKind::Inside);
        });
        let rings: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(rect) => Some(rect.stroke),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
        assert_eq!(rings, [Stroke::new(1.5, color32(theme.ui.accent))]);
    }
}
