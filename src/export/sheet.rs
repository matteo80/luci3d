//! Scheda di programmazione stampabile (HTML): per ogni scena, i fader da alzare
//! sulla centralina, divisi per tasto Scanner. Più l'elenco dei cue con la nota MIDI.

use crate::model::Project;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn build(p: &Project) -> String {
    let c = &p.console;
    let mut h = String::new();
    h.push_str("<!doctype html><html lang=\"it\"><meta charset=\"utf-8\">");
    h.push_str(&format!("<title>Scheda luci — {}</title>", esc(&p.title)));
    h.push_str(
        "<style>body{font:14px system-ui,sans-serif;margin:24px;color:#111}\
         h1{font-size:20px}h2{font-size:16px;margin:20px 0 6px;border-bottom:1px solid #999}\
         table{border-collapse:collapse;margin:4px 0 10px}td,th{border:1px solid #bbb;padding:2px 6px;text-align:center}\
         th{background:#eee}.sc{font-weight:600;text-align:left}@media print{h2{break-after:avoid}}</style>",
    );
    h.push_str(&format!("<h1>{} — scheda di programmazione</h1>", esc(&p.title)));
    h.push_str(&format!(
        "<p>Centralina: {} · canale MIDI {} · {} BPM</p>",
        esc(&c.name),
        c.midi.channel,
        p.tempo.bpm
    ));

    if !p.fixtures.is_empty() {
        h.push_str("<h2>Luci (indirizzi DMX)</h2><table><tr><th>Nome</th><th>Indirizzo</th><th>Scanner</th><th>Canali</th></tr>");
        for f in &p.fixtures {
            let (sc, fd) = c.scanner_fader(f.address as usize);
            let roles: Vec<_> = f.roles.iter().map(|r| r.short()).collect();
            h.push_str(&format!(
                "<tr><td class=sc>{}</td><td>{}</td><td>Scanner {} da fader {}</td><td>{}</td></tr>",
                esc(&f.name),
                f.address,
                sc,
                fd,
                roles.join(" ")
            ));
        }
        h.push_str("</table>");
    }

    for s in &p.scenes {
        let note = c
            .note_for(crate::model::console::Trigger::Scene { bank: s.bank, scene: s.scene })
            .map(|n| format!("nota MIDI {n} = {}", c.note_name(n)))
            .unwrap_or_else(|| "non richiamabile via MIDI".into());
        h.push_str(&format!(
            "<h2>Banco {} · Scena {} {} <small>({note})</small></h2>",
            s.bank,
            s.scene,
            esc(&s.name)
        ));
        let per = c.channels_per_scanner as usize;
        h.push_str("<table><tr><th>Scanner</th>");
        for f in 1..=per {
            h.push_str(&format!("<th>{f}</th>"));
        }
        h.push_str("</tr>");
        let mut any = false;
        for sc in 0..c.scanners as usize {
            let row = &s.values[sc * per..((sc + 1) * per).min(s.values.len())];
            if row.iter().all(|&v| v == 0) {
                continue;
            }
            any = true;
            h.push_str(&format!("<tr><td class=sc>{}</td>", sc + 1));
            for &v in row {
                if v == 0 {
                    h.push_str("<td></td>");
                } else {
                    h.push_str(&format!("<td>{v}</td>"));
                }
            }
            h.push_str("</tr>");
        }
        h.push_str("</table>");
        if !any {
            h.push_str("<p>(tutti i canali a zero)</p>");
        }
    }

    if !p.cues.is_empty() {
        h.push_str("<h2>Sequenza dei cue</h2><table><tr><th>Battuta</th><th>Tempo</th><th>Richiamo</th><th>Nota</th></tr>");
        for cue in &p.cues {
            let note = c.note_for(cue.trigger).map(|n| format!("{n} ({})", c.note_name(n))).unwrap_or_else(|| "—".into());
            h.push_str(&format!(
                "<tr><td>{}</td><td>{:.2} s</td><td>{}</td><td>{note}</td></tr>",
                p.tempo.bar_beat_label(cue.beat),
                p.tempo.beat_to_sec(cue.beat),
                cue.trigger.label()
            ));
        }
        h.push_str("</table>");
    }
    h.push_str("</html>");
    h
}
