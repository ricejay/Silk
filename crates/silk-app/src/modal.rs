use eframe::egui::{
    Align, Context, Frame, Id, Layout, Margin, Modal, ModalResponse, Response, RichText, Ui,
};

const WIDTH: f32 = 380.0;
const PADDING: i8 = 20;
const TITLE_SIZE: f32 = 16.0;
const TITLE_GAP: f32 = 8.0;
pub const SECTION_GAP: f32 = 16.0;
const BUTTON_GAP: f32 = 8.0;
const BUTTON_HEIGHT: f32 = 32.0;

/// A dialog in Silk's style: a popup frame over the dimmed window. Escape
/// and a click outside it are reported by `should_close`.
pub fn show<R>(ctx: &Context, id: Id, content: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
    let frame = Frame::popup(&ctx.global_style()).inner_margin(Margin::same(PADDING));
    Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.spacing_mut().interact_size.y = BUTTON_HEIGHT;
        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
        content(ui)
    })
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(TITLE_SIZE).strong());
    ui.add_space(TITLE_GAP);
}

/// A widget that fills its column, as the buttons of a dialog do.
pub fn stretched(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.with_layout(Layout::top_down_justified(Align::Center), add)
        .inner
}
