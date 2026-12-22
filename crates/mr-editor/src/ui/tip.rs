//! Every tip of the editor, by one rule: after the hover delay, a tip is laid out beside what it
//! describes, never over it. A widget in a menu or other pop-up has its tip beside the whole
//! menu (the side with room), so no row of it is covered; any other widget has it below or above
//! its own rectangle. What the canvas's items say goes to the hint line instead ([`super::hint`]):
//! no tip is drawn over the canvas.
use egui::{Order, PopupAnchor, RectAlign, Response, Tooltip, Ui, WidgetText};

/// Beside a menu: right of it, else left.
const BESIDE_MENU: [RectAlign; 2] = [RectAlign::RIGHT_START, RectAlign::LEFT_START];
/// Beside a widget elsewhere: below it, else above.
const BESIDE_WIDGET: [RectAlign; 2] = [RectAlign::BOTTOM_START, RectAlign::TOP_START];

/// A widget's tip: every tip of the editor is given by these two.
pub(crate) trait Tip: Sized {
    /// The tip of the words `text`.
    fn tip(self, text: impl Into<WidgetText>) -> Self;
    /// The tip drawn by `add`.
    fn tip_ui(self, add: impl FnOnce(&mut Ui)) -> Self;
}

impl Tip for Response {
    fn tip(self, text: impl Into<WidgetText>) -> Response {
        let text = text.into();
        show(self, |ui| {
            ui.label(text);
        })
    }

    fn tip_ui(self, add: impl FnOnce(&mut Ui)) -> Response {
        show(self, add)
    }
}

fn show(r: Response, add: impl FnOnce(&mut Ui)) -> Response {
    if !(r.enabled() && Tooltip::should_show_tooltip(&r, true)) {
        return r;
    }
    let (beside, aligns) = match place(&r) {
        Some(menu) => (menu, &BESIDE_MENU),
        None => (r.rect, &BESIDE_WIDGET),
    };
    let mut tip = Tooltip::always_open(r.ctx.clone(), r.layer_id, r.id, PopupAnchor::ParentRect(beside));
    tip.popup = tip.popup.align(aligns[0]).align_alternatives(&aligns[1..]);
    tip.show(add);
    r
}

/// The rectangle of the menu or pop-up `r` is in, if it is in one.
fn place(r: &Response) -> Option<egui::Rect> {
    if r.layer_id.order != Order::Foreground {
        return None;
    }
    r.ctx.memory(|m| m.area_rect(r.layer_id.id))
}
