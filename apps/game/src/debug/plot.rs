//! Curves drawn with lines, enough for times and telemetry.

use bevy_egui::egui::{
    Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, pos2, vec2,
};

pub(super) struct Curve<'a> {
    pub(super) name: &'a str,
    pub(super) color: Color32,
    pub(super) points: &'a [(f32, f32)],
}

pub(super) struct Plot<'a> {
    pub(super) title: &'a str,
    pub(super) unit: &'a str,
    pub(super) height: f32,
    /// The least that is shown. Larger values widen it.
    pub(super) range: (f32, f32),
    /// Lines across the curves, such as a limit.
    pub(super) marks: &'a [(f32, &'a str)],
    /// A moment pointed out.
    pub(super) cursor: Option<f32>,
}

pub(super) const BLUE: Color32 = Color32::from_rgb(86, 180, 233);
pub(super) const ORANGE: Color32 = Color32::from_rgb(230, 159, 0);
pub(super) const GREEN: Color32 = Color32::from_rgb(0, 190, 140);

impl Plot<'_> {
    pub(super) fn show(&self, ui: &mut Ui, curves: &[Curve]) -> Response {
        ui.horizontal(|ui| {
            ui.strong(format!("{} ({})", self.title, self.unit));
            if curves.len() > 1 {
                for curve in curves {
                    ui.colored_label(curve.color, curve.name);
                }
            }
        });
        let size = vec2(ui.available_width().max(240.0), self.height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        let paint = ui.painter_at(rect);
        let (faint, text) = (ui.visuals().weak_text_color(), ui.visuals().text_color());
        paint.rect_filled(rect, 2.0, ui.visuals().extreme_bg_color);

        let all = || {
            curves
                .iter()
                .flat_map(|c| c.points)
                .filter(|p| p.1.is_finite())
        };
        let (mut low, mut high) = self.range;
        let (mut from, mut to) = (f32::INFINITY, f32::NEG_INFINITY);
        for &(x, y) in all() {
            (low, high) = (low.min(y), high.max(y));
            (from, to) = (from.min(x), to.max(x));
        }
        let (width, span) = ((to - from).max(1e-6), (high - low).max(1e-6));
        let place = |x: f32, y: f32| -> Pos2 {
            pos2(
                rect.left() + (x - from) / width * rect.width(),
                rect.bottom() - (y - low) / span * rect.height(),
            )
        };

        let font = FontId::monospace(10.0);
        if low < 0.0 && high > 0.0 {
            paint.hline(rect.x_range(), place(from, 0.0).y, Stroke::new(1.0, faint));
        }
        for (value, name) in self.marks {
            let y = place(from, *value).y;
            paint.hline(rect.x_range(), y, Stroke::new(1.0, Color32::LIGHT_RED));
            let at = pos2(rect.right() - 3.0, y);
            paint.text(at, Align2::RIGHT_BOTTOM, name, font.clone(), text);
        }
        for curve in curves {
            for line in simplified(curve.points, rect, &place) {
                paint.line(line, Stroke::new(1.5, curve.color));
            }
        }
        if let Some(x) = self.cursor.filter(|x| (from..=to).contains(x)) {
            paint.vline(place(x, low).x, rect.y_range(), Stroke::new(1.0, text));
        }
        let corner = |at, align, value: f32| {
            paint.text(at, align, format!("{value:.1}"), font.clone(), faint);
        };
        corner(rect.left_top() + vec2(3.0, 1.0), Align2::LEFT_TOP, high);
        corner(
            rect.left_bottom() + vec2(3.0, -1.0),
            Align2::LEFT_BOTTOM,
            low,
        );

        if let Some(pointer) = response.hover_pos() {
            let x = from + (pointer.x - rect.left()) / rect.width() * width;
            paint.vline(pointer.x, rect.y_range(), Stroke::new(1.0, faint));
            return response.on_hover_ui_at_pointer(|ui| {
                for curve in curves {
                    let after = curve.points.partition_point(|p| p.0 < x);
                    if let Some((_, y)) = curve.points.get(after.min(curve.points.len() - 1)) {
                        let line = format!("{} : {y:.2} {}", curve.name, self.unit);
                        ui.colored_label(curve.color, line);
                    }
                }
            });
        }
        response
    }
}

/// Keeps the extremes of each column of pixels, so that a short peak is never lost. Values that
/// are not numbers cut the line.
fn simplified(
    points: &[(f32, f32)],
    rect: Rect,
    place: &impl Fn(f32, f32) -> Pos2,
) -> Vec<Vec<Pos2>> {
    let mut lines = vec![Vec::new()];
    let column = |p: &(f32, f32)| (place(p.0, 0.0).x - rect.left()) as i32;
    for part in points.chunk_by(|a, b| a.1.is_finite() == b.1.is_finite()) {
        if !part[0].1.is_finite() {
            lines.push(Vec::new());
            continue;
        }
        let Some(line) = lines.last_mut() else {
            continue;
        };
        for group in part.chunk_by(|a, b| column(a) == column(b)) {
            let by_height = |a: &&(f32, f32), b: &&(f32, f32)| a.1.total_cmp(&b.1);
            let extremes = [
                group.iter().min_by(by_height),
                group.iter().max_by(by_height),
            ];
            line.extend(extremes.into_iter().flatten().map(|p| place(p.0, p.1)));
        }
    }
    lines.retain(|line| line.len() > 1);
    lines
}
