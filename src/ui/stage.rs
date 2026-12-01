//! Vista 2D del palco: frontale (dal pubblico) e pianta (dall'alto), con fasci e fumo.
//! Le luci si spostano trascinandole.

use crate::model::fixture::{Fixture, FixtureState};
use crate::model::Project;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    Persp,
    Front,
    Top,
}

pub struct StageState {
    pub view: ViewKind,
    pub selected: Option<usize>,
    dragging: Option<usize>,
}

impl Default for StageState {
    fn default() -> Self {
        Self { view: ViewKind::Persp, selected: None, dragging: None }
    }
}

const BEAM_HALF_ANGLE: f32 = 12.0;

/// Direzione del fascio (x destra, y su, z verso il pubblico)
pub fn beam_dir(f: &Fixture, s: &FixtureState) -> [f32; 3] {
    let mut pan = f.aim[0];
    let mut tilt = f.aim[1];
    if let Some(p) = s.pan {
        pan += (p.min(1.0) - 0.5) * f.pan_max;
    }
    if let Some(t) = s.tilt {
        tilt += (t.min(1.0) - 0.5) * f.tilt_max;
    }
    let (pan, tilt) = (pan.to_radians(), tilt.to_radians());
    [tilt.sin() * pan.sin(), -tilt.cos(), tilt.sin() * pan.cos()]
}

/// Colore con trasparenza premoltiplicata nello spazio gamma (fusione prevedibile)
fn tint(r: f32, g: f32, b: f32, alpha: f32) -> Color32 {
    let a = alpha.clamp(0.0, 1.0);
    Color32::from_rgba_premultiplied((r * a) as u8, (g * a) as u8, (b * a) as u8, (a * 255.0) as u8)
}

fn color(s: &FixtureState, alpha: f32) -> Color32 {
    let c = |v: f32| 40.0 + v * 215.0;
    tint(c(s.rgb[0]), c(s.rgb[1]), c(s.rgb[2]), alpha)
}

/// Barra della vista con le schede. Restituisce true se è scelta la vista 3D (disegnata altrove).
pub fn header(ui: &mut egui::Ui, st: &mut StageState, project: &mut Project, dirty: &mut bool) -> bool {
    ui.horizontal(|ui| {
        ui.selectable_value(&mut st.view, ViewKind::Persp, "3D");
        ui.selectable_value(&mut st.view, ViewKind::Front, "Vista frontale");
        ui.selectable_value(&mut st.view, ViewKind::Top, "Pianta");
        ui.separator();
        ui.label("Palco (m):");
        for (i, n) in ["L", "H", "P"].iter().enumerate() {
            if ui.add(egui::DragValue::new(&mut project.stage[i]).range(1.0..=60.0).speed(0.1).prefix(format!("{n} "))).changed() {
                *dirty = true;
            }
        }
    });
    st.view == ViewKind::Persp
}

/// Vista 2D (frontale o pianta)
pub fn show(ui: &mut egui::Ui, st: &mut StageState, project: &mut Project, dmx: &[u8], time_s: f64, dirty: &mut bool) {
    let avail = ui.available_size();
    let (resp, painter) = ui.allocate_painter(avail, Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, 0.0, Color32::from_rgb(10, 10, 14));

    let [w, h, d] = project.stage;
    // Estensione della vista in metri: x da -w/2 a w/2; verticale 0..h (frontale) o -d/2..d/2 (pianta)
    let (vw, vh) = match st.view {
        ViewKind::Top => (w, d),
        _ => (w, h),
    };
    let margin = 30.0;
    let scale = ((rect.width() - 2.0 * margin) / vw).min((rect.height() - 2.0 * margin) / vh).max(1.0);
    let origin = match st.view {
        ViewKind::Top => rect.center(),
        _ => pos2(rect.center().x, rect.center().y + vh * scale / 2.0),
    };
    // metri → schermo
    let to_screen = |p: [f32; 3]| -> Pos2 {
        match st.view {
            ViewKind::Top => pos2(origin.x + p[0] * scale, origin.y + p[2] * scale),
            _ => pos2(origin.x + p[0] * scale, origin.y - p[1] * scale),
        }
    };

    // Palco
    let stage_rect = Rect::from_two_pos(to_screen([-w / 2.0, 0.0, -d / 2.0]), to_screen([w / 2.0, h, d / 2.0]));
    painter.rect_filled(stage_rect, 0.0, Color32::from_rgb(22, 22, 28));
    painter.rect_stroke(stage_rect, 0.0, Stroke::new(1.0_f32, Color32::from_gray(60)), StrokeKind::Inside);
    let label = if st.view == ViewKind::Top { "lato pubblico" } else { "pavimento" };
    painter.text(pos2(stage_rect.center().x, stage_rect.bottom() + 4.0), Align2::CENTER_TOP, label, FontId::proportional(11.0), Color32::from_gray(110));

    let states: Vec<FixtureState> = project.fixtures.iter().map(|f| f.state(dmx)).collect();
    let fog = states.iter().map(|s| s.fog).fold(0.0f32, f32::max);
    let haze = 0.15 + 0.6 * fog;

    // Fumo
    if fog > 0.01 {
        for (f, s) in project.fixtures.iter().zip(&states) {
            if s.fog > 0.01 {
                let c = to_screen(f.pos);
                // Nuvola che si allarga verso il centro del palco
                let toward = if f.pos[0] > 0.0 { -1.0 } else { 1.0 };
                for k in 0..6 {
                    let r = (0.25 + k as f32 * 0.12) * (0.5 + s.fog) * scale;
                    let off = vec2(toward * k as f32 * 0.35 * scale, -(k as f32) * 0.12 * scale);
                    painter.circle_filled(c + off, r, tint(190.0, 195.0, 205.0, s.fog * 0.08));
                }
            }
        }
        painter.rect_filled(stage_rect, 0.0, tint(190.0, 195.0, 205.0, fog * 0.07));
    }

    // Fasci
    for (f, s) in project.fixtures.iter().zip(&states) {
        let mut on = s.intensity;
        if s.strobe > 0.05 {
            let hz = 1.0 + s.strobe as f64 * 15.0;
            if (time_s * hz).fract() > 0.3 {
                on = 0.0;
            }
        }
        if on < 0.01 || f.roles.iter().all(|r| *r == crate::model::fixture::Role::Fog) {
            continue;
        }
        let dir = beam_dir(f, s);
        // Lunghezza fino al pavimento (o 2 × larghezza del palco)
        let len = if dir[1] < -0.05 { (f.pos[1] / -dir[1]).min(w * 2.0) } else { w * 2.0 };
        let end = [f.pos[0] + dir[0] * len, f.pos[1] + dir[1] * len, f.pos[2] + dir[2] * len];
        let a = to_screen(f.pos);
        let b = to_screen(end);
        let spread = len * BEAM_HALF_ANGLE.to_radians().tan() * scale;
        let axis = (b - a).normalized();
        let perp = vec2(-axis.y, axis.x);
        let alpha = on * haze;
        if (b - a).length() > 2.0 {
            painter.add(Shape::convex_polygon(
                vec![a + perp * 2.0, b + perp * spread, b - perp * spread, a - perp * 2.0],
                color(s, alpha * 0.55),
                Stroke::NONE,
            ));
        }
        // Chiazza di luce sul pavimento
        if dir[1] < -0.05 {
            let pool = if st.view == ViewKind::Top {
                Shape::circle_filled(b, spread.max(4.0), color(s, on * 0.5))
            } else {
                Shape::ellipse_filled(b, vec2(spread.max(4.0), 3.0), color(s, on * 0.8))
            };
            painter.add(pool);
        }
    }

    // Corpi luce
    let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
    let hit = pointer.and_then(|p| {
        project.fixtures.iter().enumerate().rev().find(|(_, f)| to_screen(f.pos).distance(p) < 10.0).map(|(i, _)| i)
    });
    for (i, (f, s)) in project.fixtures.iter().zip(&states).enumerate() {
        let c = to_screen(f.pos);
        let fill = if s.intensity > 0.01 { color(s, 1.0) } else { Color32::from_gray(50) };
        painter.circle_filled(c, 7.0, fill);
        let sel = st.selected == Some(i);
        painter.circle_stroke(c, 8.0, Stroke::new(if sel { 2.0_f32 } else { 1.0 }, if sel { Color32::WHITE } else { Color32::from_gray(140) }));
        painter.text(c + vec2(0.0, -11.0), Align2::CENTER_BOTTOM, &f.name, FontId::proportional(11.0), Color32::from_gray(190));
    }

    // Trascinamento
    if resp.drag_started() {
        st.dragging = hit;
        if hit.is_some() {
            st.selected = hit;
        }
    }
    if resp.clicked() {
        st.selected = hit;
    }
    if let (Some(i), Some(p)) = (st.dragging, pointer) {
        if resp.dragged() {
            let x = ((p.x - origin.x) / scale).clamp(-w / 2.0, w / 2.0);
            let f = &mut project.fixtures[i];
            f.pos[0] = (x * 10.0).round() / 10.0;
            if st.view == ViewKind::Top {
                f.pos[2] = (((p.y - origin.y) / scale).clamp(-d / 2.0, d / 2.0) * 10.0).round() / 10.0;
            } else {
                f.pos[1] = (((origin.y - p.y) / scale).clamp(0.0, h) * 10.0).round() / 10.0;
            }
            *dirty = true;
        }
    }
    if resp.drag_stopped() {
        st.dragging = None;
    }
    if project.fixtures.is_empty() {
        painter.text(rect.center(), Align2::CENTER_CENTER, "Aggiungi le luci dal pannello a destra", FontId::proportional(14.0), Color32::from_gray(130));
    }
}
