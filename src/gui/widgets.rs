//! Right-to-left variants of egui's checkbox and radio button.
//!
//! egui 0.29 always draws the indicator of a `Checkbox` or `RadioButton` at
//! the left edge of the widget and the label to its right, so in an Arabic
//! window the boxes would sit on the wrong side. For right-to-left locales we
//! paint the same widget mirrored: indicator at the right edge, label running
//! from the left edge up to the spacing. Left-to-right locales delegate to the
//! stock widgets unchanged.

use std::sync::Arc;

use eframe::egui::{
    self, pos2, vec2, Color32, Galley, NumExt, Response, RichText, Sense, Shape, TextStyle, Ui,
    Vec2, WidgetInfo, WidgetText, WidgetType,
};

struct Parts {
    rect: egui::Rect,
    response: Response,
    galley: Option<Arc<Galley>>,
}

/// Lay out icon + label exactly like the stock widget, then allocate the row.
fn allocate(ui: &mut Ui, text: &str, color: Color32) -> Parts {
    let spacing = ui.spacing().clone();
    let icon_width = spacing.icon_width;
    let total_extra = vec2(icon_width + spacing.icon_spacing, 0.0);
    let available = ui.available_width();
    let wrap_width = if available.is_finite() {
        (available - total_extra.x).max(0.0)
    } else {
        240.0
    };
    let text = WidgetText::from(RichText::new(text.to_string()).color(color));
    let galley = text.into_galley(ui, None, wrap_width, TextStyle::Button);
    let mut desired_size = (total_extra + galley.size()).at_least(spacing.interact_size);
    desired_size = desired_size.at_least(Vec2::splat(spacing.interact_size.y));
    desired_size.y = desired_size.y.max(icon_width);
    let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
    Parts {
        rect,
        response,
        galley: Some(galley),
    }
}

/// Same geometry as [`egui::style::Spacing::icon_rectangles`], mirrored so the
/// box is centred on the right edge of the widget.
fn icon_rectangles(ui: &Ui, rect: egui::Rect) -> (egui::Rect, egui::Rect) {
    let spacing = ui.spacing();
    let big = egui::Rect::from_center_size(
        pos2(rect.right() - spacing.icon_width / 2.0, rect.center().y),
        vec2(spacing.icon_width, spacing.icon_width),
    );
    let small = egui::Rect::from_center_size(big.center(), Vec2::splat(spacing.icon_width_inner));
    (small, big)
}

/// Label starts at the left edge, opposite the indicator on the right.
fn paint_galley(ui: &Ui, rect: egui::Rect, galley: &Option<Arc<Galley>>, color: Color32) {
    if let Some(galley) = galley {
        let pos = pos2(rect.left(), rect.center().y - 0.5 * galley.size().y);
        ui.painter().galley(pos, galley.clone(), color);
    }
}

/// Checkbox with the indicator on the right when `rtl` is true.
pub(crate) fn checkbox(
    ui: &mut Ui,
    rtl: bool,
    checked: &mut bool,
    text: String,
    color: Color32,
) -> Response {
    if !rtl {
        return ui.checkbox(checked, RichText::new(text).color(color));
    }
    let Parts {
        rect,
        mut response,
        galley,
    } = allocate(ui, &text, color);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let value = *checked;
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Checkbox,
            ui.is_enabled(),
            value,
            galley.as_ref().map_or("", |g| g.text()),
        )
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let (small, big) = icon_rectangles(ui, rect);
        ui.painter().add(egui::epaint::RectShape::new(
            big.expand(visuals.expansion),
            visuals.rounding,
            visuals.bg_fill,
            visuals.bg_stroke,
        ));
        if value {
            ui.painter().add(Shape::line(
                vec![
                    pos2(small.left(), small.center().y),
                    pos2(small.center().x, small.bottom()),
                    pos2(small.right(), small.top()),
                ],
                visuals.fg_stroke,
            ));
        }
        paint_galley(ui, rect, &galley, visuals.text_color());
    }
    response
}

/// Radio button with the circle on the right when `rtl` is true.
pub(crate) fn radio(
    ui: &mut Ui,
    rtl: bool,
    selected: bool,
    text: String,
    color: Color32,
) -> Response {
    if !rtl {
        return ui.radio(selected, RichText::new(text).color(color));
    }
    let Parts {
        rect,
        response,
        galley,
    } = allocate(ui, &text, color);
    let value = selected;
    response.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::RadioButton,
            ui.is_enabled(),
            value,
            galley.as_ref().map_or("", |g| g.text()),
        )
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let (small, big) = icon_rectangles(ui, rect);
        let painter = ui.painter();
        painter.add(egui::epaint::CircleShape {
            center: big.center(),
            radius: big.width() / 2.0 + visuals.expansion,
            fill: visuals.bg_fill,
            stroke: visuals.bg_stroke,
        });
        if value {
            painter.add(egui::epaint::CircleShape {
                center: small.center(),
                radius: small.width() / 3.0,
                fill: visuals.fg_stroke.color,
                stroke: Default::default(),
            });
        }
        paint_galley(ui, rect, &galley, visuals.text_color());
    }
    response
}

/// `ui.radio_value` equivalent using [`radio`]: a click selects `value`.
pub(crate) fn radio_value<T: PartialEq>(
    ui: &mut Ui,
    rtl: bool,
    current: &mut T,
    value: T,
    text: String,
    color: Color32,
) -> Response {
    if !rtl {
        return ui.radio_value(current, value, RichText::new(text).color(color));
    }
    let selected = *current == value;
    let mut response = radio(ui, true, selected, text, color);
    if response.clicked() && *current != value {
        *current = value;
        response.mark_changed();
    }
    response
}
