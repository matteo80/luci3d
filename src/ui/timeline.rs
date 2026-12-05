//! Timeline a battute: righello, forma d'onda allineata alla griglia, corsia dei cue.

use crate::audio::AudioClip;
use crate::model::console::Trigger;
use crate::model::{Cue, Project};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind};

pub struct TimelineState {
    pub px_per_beat: f32,
    /// Primo battito visibile a sinistra
    pub scroll_beat: f64,
    /// Suddivisioni del quarto per l'aggancio (0 = battuta intera)
    pub snap_div: u32,
    pub selected: Option<usize>,
    pub follow: bool,
    /// Richiesta di "Adatta": zoom per vedere tutto il brano
    pub fit: bool,
    drag_origin: Option<f64>,
    /// Trascinamento della barra di scorrimento: (presa in px, inizio e fine dell'intervallo)
    sb_drag: Option<(f32, f64, f64)>,
    /// Forma d'onda già pronta: si rifà solo se cambiano zoom, scorrimento, tempo o audio
    wave_cache: Option<(WaveKey, egui::Shape)>,
}

#[derive(PartialEq)]
struct WaveKey {
    rect: Rect,
    scroll_beat: f64,
    px_per_beat: f32,
    tempo: crate::model::tempo::TempoMap,
    clip: (usize, f64),
    color: Color32,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            px_per_beat: 40.0,
            scroll_beat: -1.0,
            snap_div: 1,
            selected: None,
            follow: true,
            fit: false,
            drag_origin: None,
            sb_drag: None,
            wave_cache: None,
        }
    }
}

impl TimelineState {
    pub fn snap(&self, beat: f64, beats_per_bar: u32) -> f64 {
        if self.snap_div == 0 {
            let b = beats_per_bar.max(1) as f64;
            (beat / b).round() * b
        } else {
            let d = self.snap_div as f64;
            (beat * d).round() / d
        }
    }
}

/// Azioni chieste dalla timeline all'applicazione
pub enum TimelineAction {
    Seek(f64),
}

pub fn trigger_color(t: &Trigger) -> Color32 {
    match t {
        Trigger::Scene { bank, scene } => {
            let h = ((*bank as f32 * 0.13 + *scene as f32 * 0.125) % 1.0) * 6.0;
            let x = 1.0 - ((h % 2.0) - 1.0).abs();
            let (r, g, b) = match h as u32 {
                0 => (1.0, x, 0.0),
                1 => (x, 1.0, 0.0),
                2 => (0.0, 1.0, x),
                3 => (0.0, x, 1.0),
                4 => (x, 0.0, 1.0),
                _ => (1.0, 0.0, x),
            };
            Color32::from_rgb((70.0 + r * 150.0) as u8, (70.0 + g * 150.0) as u8, (70.0 + b * 150.0) as u8)
        }
        Trigger::Chase { .. } => Color32::from_rgb(220, 160, 40),
        Trigger::Blackout => Color32::from_gray(60),
    }
}

pub fn show(
    ui: &mut egui::Ui,
    st: &mut TimelineState,
    project: &mut Project,
    clip: Option<&AudioClip>,
    playhead_sec: f64,
    playing: bool,
    current: Trigger,
    dirty: &mut bool,
) -> Option<TimelineAction> {
    let pal = crate::ui::theme::pal();
    let mut action = None;
    let avail = ui.available_size();
    const SB_H: f32 = 12.0;
    let (resp, painter) = ui.allocate_painter(vec2(avail.x, (avail.y - SB_H - ui.spacing().item_spacing.y).max(140.0)), Sense::click_and_drag());
    let rect = resp.rect;
    let (sb_rect, sb_resp) = ui.allocate_exact_size(vec2(avail.x, SB_H), Sense::click_and_drag());
    let tm = project.tempo.clone();
    let ruler_h = 22.0;
    let wave_h = ((rect.height() - ruler_h) * 0.5).clamp(40.0, 140.0);
    let ruler = Rect::from_min_size(rect.min, vec2(rect.width(), ruler_h));
    let wave = Rect::from_min_size(pos2(rect.left(), ruler.bottom()), vec2(rect.width(), wave_h));
    let lane = Rect::from_min_max(pos2(rect.left(), wave.bottom()), rect.max);

    // Zoom (Ctrl+rotella) e scorrimento (rotella)
    if resp.hovered() {
        let (scroll, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
        if zoom != 1.0 {
            let anchor_x = hover.map(|p| p.x).unwrap_or(rect.center().x);
            let anchor_beat = st.scroll_beat + ((anchor_x - rect.left()) / st.px_per_beat) as f64;
            st.px_per_beat = (st.px_per_beat * zoom).clamp(4.0, 400.0);
            st.scroll_beat = anchor_beat - ((anchor_x - rect.left()) / st.px_per_beat) as f64;
        }
        let d = if scroll.x.abs() > scroll.y.abs() { scroll.x } else { scroll.y };
        if d != 0.0 {
            st.scroll_beat -= (d / st.px_per_beat) as f64;
            st.follow = false;
        }
    }

    // Estensione del brano: audio, cue e sezioni, più due battute di margine
    let bpb_f = tm.beats_per_bar.max(1) as f64;
    let song_start = -1.0f64.min(project.cues.first().map(|c| c.beat).unwrap_or(0.0));
    let mut song_end = clip.map(|c| tm.sec_to_beat(c.duration())).unwrap_or(0.0);
    song_end = song_end.max(project.cues.iter().map(|c| c.beat).fold(0.0, f64::max));
    song_end = song_end.max(project.sections.iter().map(|s| s.beat).fold(0.0, f64::max));
    song_end = (song_end + 2.0 * bpb_f).max(song_start + 16.0 * bpb_f);
    if st.fit {
        st.fit = false;
        st.px_per_beat = (rect.width() / (song_end - song_start) as f32).clamp(4.0, 400.0);
        st.scroll_beat = song_start;
        st.follow = false;
    }

    // Barra di scorrimento: trascina il cursore, o clicca sulla barra per saltare lì
    let visible_beats = (rect.width() / st.px_per_beat) as f64;
    let (lo, hi) = st.sb_drag.map(|(_, a, b)| (a, b)).unwrap_or((
        song_start.min(st.scroll_beat),
        song_end.max(st.scroll_beat + visible_beats),
    ));
    let span = (hi - lo).max(1e-6);
    let track_w = sb_rect.width().max(1.0);
    let thumb_w = ((visible_beats / span) as f32 * track_w).clamp(20.0_f32.min(track_w), track_w);
    let free_w = (track_w - thumb_w).max(1e-3);
    let free_beats = (span - visible_beats).max(0.0);
    let thumb_x0 = |scroll: f64| sb_rect.left() + if free_beats > 0.0 { ((scroll - lo) / free_beats) as f32 * free_w } else { 0.0 };
    if let Some(p) = sb_resp.interact_pointer_pos() {
        if sb_resp.drag_started() || (sb_resp.clicked() && st.sb_drag.is_none()) {
            let x0 = thumb_x0(st.scroll_beat);
            let grab = if p.x >= x0 && p.x <= x0 + thumb_w { p.x - x0 } else { thumb_w * 0.5 };
            st.sb_drag = Some((grab, lo, hi));
        }
        if let Some((grab, _, _)) = st.sb_drag {
            let t = ((p.x - grab - sb_rect.left()) / free_w).clamp(0.0, 1.0) as f64;
            st.scroll_beat = lo + t * free_beats;
            st.follow = false;
        }
    }
    if sb_resp.drag_stopped() || (!sb_resp.dragged() && !sb_resp.is_pointer_button_down_on()) {
        st.sb_drag = None;
    }

    let playhead_beat = tm.sec_to_beat(playhead_sec);
    if playing && st.follow && (playhead_beat > st.scroll_beat + visible_beats * 0.85 || playhead_beat < st.scroll_beat) {
        st.scroll_beat = playhead_beat - visible_beats * 0.15;
    }
    let x_of = |beat: f64| rect.left() + ((beat - st.scroll_beat) as f32) * st.px_per_beat;
    let beat_of = |x: f32| st.scroll_beat + ((x - rect.left()) / st.px_per_beat) as f64;

    // Sfondi
    painter.rect_filled(rect, 0.0, pal.tl_bg);
    painter.rect_filled(ruler, 0.0, pal.tl_ruler);
    painter.rect_filled(lane, 0.0, pal.tl_lane);

    // Griglia
    let bpb = tm.beats_per_bar.max(1) as i64;
    let first = st.scroll_beat.floor() as i64;
    let last = (st.scroll_beat + visible_beats).ceil() as i64;
    let bar_every = if st.px_per_beat * bpb as f32 > 50.0 { 1 } else { ((50.0 / (st.px_per_beat * bpb as f32)).ceil() as i64).max(1) };
    for b in first..=last {
        let x = x_of(b as f64);
        let is_bar = b.rem_euclid(bpb) == 0;
        let bar = b.div_euclid(bpb);
        if is_bar {
            painter.line_segment([pos2(x, ruler.top()), pos2(x, rect.bottom())], Stroke::new(1.0_f32, pal.tl_bar));
            if bar.rem_euclid(bar_every) == 0 {
                painter.text(pos2(x + 3.0, ruler.center().y), Align2::LEFT_CENTER, format!("{}", bar + 1), FontId::proportional(12.0), pal.tl_ruler_text);
            }
        } else if st.px_per_beat > 8.0 {
            painter.line_segment([pos2(x, ruler.bottom() - 6.0), pos2(x, rect.bottom())], Stroke::new(1.0_f32, pal.tl_beat));
        }
        if st.snap_div > 1 && st.px_per_beat / st.snap_div as f32 > 8.0 {
            for k in 1..st.snap_div {
                let xs = x_of(b as f64 + k as f64 / st.snap_div as f64);
                painter.line_segment([pos2(xs, lane.top()), pos2(xs, lane.bottom())], Stroke::new(1.0_f32, pal.tl_sub));
            }
        }
    }

    // Forma d'onda (ogni colonna di pixel → intervallo di secondi tramite la mappa del tempo)
    if let Some(clip) = clip {
        let key = WaveKey {
            rect: wave,
            scroll_beat: st.scroll_beat,
            px_per_beat: st.px_per_beat,
            tempo: tm.clone(),
            clip: (clip as *const AudioClip as usize, clip.duration()),
            color: pal.wave,
        };
        if st.wave_cache.as_ref().map(|(k, _)| *k != key).unwrap_or(true) {
            // Una sola mesh di rettangoli larghi un pixel: niente da ricalcolare nei fotogrammi seguenti
            let mid = wave.center().y;
            let half = wave.height() * 0.48;
            let mut mesh = egui::Mesh::default();
            let mut x = rect.left();
            while x < rect.right() {
                let a = tm.beat_to_sec(beat_of(x));
                let b = tm.beat_to_sec(beat_of(x + 1.0));
                if b > 0.0 && a < clip.duration() {
                    let p = clip.peak_between(a, b).min(1.0) * half;
                    if p > 0.3 {
                        mesh.add_colored_rect(Rect::from_min_max(pos2(x - 0.5, mid - p), pos2(x + 0.5, mid + p)), key.color);
                    }
                }
                x += 1.0;
            }
            st.wave_cache = Some((key, egui::Shape::mesh(mesh)));
        }
        if let Some((_, shape)) = &st.wave_cache {
            painter.add(shape.clone());
        }
        // Inizio audio
        let x0 = x_of(tm.sec_to_beat(0.0));
        painter.line_segment([pos2(x0, wave.top()), pos2(x0, wave.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(80, 200, 120)));
    } else {
        painter.text(wave.center(), Align2::CENTER_CENTER, "Nessun audio: File > Carica audio…", FontId::proportional(13.0), Color32::from_gray(120));
    }

    // Sezioni
    for s in &project.sections {
        let x = x_of(s.beat);
        painter.text(pos2(x + 2.0, wave.top() + 2.0), Align2::LEFT_TOP, &s.name, FontId::proportional(12.0), pal.section);
    }

    // Cue
    let cue_rect = |c: &Cue| -> Rect {
        let x = x_of(c.beat);
        let w = (painter.layout_no_wrap(c.trigger.label(), FontId::proportional(12.0), Color32::WHITE).size().x + 8.0).max(st.px_per_beat * 0.25);
        Rect::from_min_size(pos2(x, lane.top() + 6.0), vec2(w, (lane.height() - 12.0).min(30.0)))
    };
    let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
    let hit = pointer.and_then(|p| {
        if !lane.contains(p) {
            return None;
        }
        project.cues.iter().enumerate().rev().find(|(_, c)| cue_rect(c).contains(p)).map(|(i, _)| i)
    });

    for (i, c) in project.cues.iter().enumerate() {
        let r = cue_rect(c);
        if r.right() < rect.left() || r.left() > rect.right() {
            continue;
        }
        let col = trigger_color(&c.trigger);
        painter.rect_filled(r, 3.0, col.gamma_multiply(0.85));
        painter.line_segment([pos2(r.left(), wave.top()), pos2(r.left(), r.bottom())], Stroke::new(1.0_f32, col.gamma_multiply(0.6)));
        if st.selected == Some(i) {
            painter.rect_stroke(r, 3.0, Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Outside);
        }
        let txt = if c.trigger == Trigger::Blackout { Color32::WHITE } else { Color32::BLACK };
        painter.text(pos2(r.left() + 4.0, r.center().y), Align2::LEFT_CENTER, c.trigger.label(), FontId::proportional(12.0), txt);
    }

    // Interazione
    if let Some(p) = pointer {
        let beat = st.snap(beat_of(p.x), tm.beats_per_bar);
        if resp.drag_started() || resp.clicked() || resp.secondary_clicked() {
            if ruler.contains(p) || wave.contains(p) {
                action = Some(TimelineAction::Seek(tm.beat_to_sec(beat_of(p.x)).max(0.0)));
            }
        }
        if resp.dragged() && (ruler.contains(p) || wave.contains(p)) && st.drag_origin.is_none() {
            action = Some(TimelineAction::Seek(tm.beat_to_sec(beat_of(p.x)).max(0.0)));
        }
        if lane.contains(p) || st.drag_origin.is_some() {
            if resp.secondary_clicked() {
                if let Some(i) = hit {
                    project.cues.remove(i);
                    st.selected = None;
                    *dirty = true;
                }
            } else if resp.drag_started() {
                if let Some(i) = hit {
                    st.selected = Some(i);
                    st.drag_origin = Some(project.cues[i].beat - beat_of(p.x));
                }
            } else if resp.dragged() {
                if let (Some(i), Some(off)) = (st.selected, st.drag_origin) {
                    if let Some(c) = project.cues.get_mut(i) {
                        let nb = st.snap(beat_of(p.x) + off, tm.beats_per_bar);
                        if nb != c.beat {
                            c.beat = nb;
                            *dirty = true;
                        }
                    }
                }
            } else if resp.clicked() {
                if let Some(i) = hit {
                    st.selected = Some(i);
                } else {
                    project.cues.push(Cue::new(beat, current));
                    *dirty = true;
                    st.selected = None;
                    project.sort_cues();
                    st.selected = project.cues.iter().position(|c| c.beat == beat && c.trigger == current);
                }
            }
        }
        // Anteprima della posizione di inserimento
        if lane.contains(p) && hit.is_none() && st.drag_origin.is_none() {
            let x = x_of(beat);
            painter.line_segment([pos2(x, lane.top()), pos2(x, lane.bottom())], Stroke::new(1.0_f32, Color32::from_white_alpha(60)));
            resp.clone().on_hover_text_at_pointer(format!("Clic: aggiungi {} a {}", current.label(), tm.bar_beat_label(beat)));
        }
    }
    if resp.drag_stopped() {
        if st.drag_origin.take().is_some() {
            let sel = st.selected.and_then(|i| project.cues.get(i).cloned());
            project.sort_cues();
            st.selected = sel.and_then(|s| project.cues.iter().position(|c| *c == s));
        }
    }

    // Barra di scorrimento (disegnata con lo scorrimento di questo fotogramma)
    let sbp = ui.painter_at(sb_rect);
    sbp.rect_filled(sb_rect, 3.0, Color32::from_gray(34));
    let x0 = thumb_x0(st.scroll_beat).clamp(sb_rect.left(), sb_rect.right() - thumb_w);
    let thumb = Rect::from_min_size(pos2(x0, sb_rect.top() + 2.0), vec2(thumb_w, sb_rect.height() - 4.0));
    let hot = sb_resp.hovered() || st.sb_drag.is_some();
    sbp.rect_filled(thumb, 3.0, Color32::from_gray(if hot { 150 } else { 105 }));
    // Posizione della testina sulla barra
    let xph = sb_rect.left() + (((playhead_beat - lo) / span) as f32 * track_w).clamp(0.0, track_w);
    sbp.line_segment([pos2(xph, sb_rect.top()), pos2(xph, sb_rect.bottom())], Stroke::new(1.5_f32, pal.playhead));

    // Testina
    let xp = x_of(playhead_beat);
    painter.line_segment([pos2(xp, rect.top()), pos2(xp, rect.bottom())], Stroke::new(2.0_f32, pal.playhead));
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0_f32, pal.line), StrokeKind::Inside);
    action
}
