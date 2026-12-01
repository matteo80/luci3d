//! Import delle definizioni di fixture di QLC+ (.qxf, XML).
//!
//! La libreria completa è nel repository di QLC+ (cartella resources/fixtures, licenza Apache 2.0)
//! ed è installata insieme a QLC+. Anche Open Fixture Library esporta in questo formato.

use super::fixture::{Cap, CapKind, Fixture, Role};

#[derive(Clone, Debug)]
pub struct QxfChannel {
    pub name: String,
    pub role: Role,
    pub caps: Vec<Cap>,
}

#[derive(Clone, Debug)]
pub struct QxfMode {
    pub name: String,
    pub channels: Vec<QxfChannel>,
}

#[derive(Clone, Debug)]
pub struct QxfDef {
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    pub modes: Vec<QxfMode>,
    pub pan_max: Option<f32>,
    pub tilt_max: Option<f32>,
}

fn child_text<'a>(n: roxmltree::Node<'a, 'a>, tag: &str) -> Option<&'a str> {
    n.children().find(|c| c.has_tag_name(tag)).and_then(|c| c.text()).map(str::trim)
}

fn role_from_preset(p: &str) -> Option<Role> {
    Some(match p {
        "PositionPan" | "PositionXAxis" => Role::Pan,
        "PositionPanFine" => Role::PanFine,
        "PositionTilt" | "PositionYAxis" => Role::Tilt,
        "PositionTiltFine" => Role::TiltFine,
        "IntensityMasterDimmer" | "IntensityDimmer" => Role::Dimmer,
        "IntensityRed" => Role::Red,
        "IntensityGreen" => Role::Green,
        "IntensityBlue" => Role::Blue,
        "IntensityWhite" => Role::White,
        "IntensityAmber" => Role::Amber,
        _ if p.starts_with("SpeedPanTilt") => Role::Speed,
        _ if p.starts_with("Shutter") || p.starts_with("Strobe") => Role::Strobe,
        _ if p.starts_with("ColorMacro") || p.starts_with("ColorWheel") => Role::Macro,
        _ if p.starts_with("Reset") => Role::Reset,
        _ => return None,
    })
}

fn role_from_group(group: &str, byte: &str, colour: Option<&str>, name: &str) -> Role {
    let lname = name.to_lowercase();
    match group {
        "Intensity" => match colour {
            Some("Red") => Role::Red,
            Some("Green") => Role::Green,
            Some("Blue") => Role::Blue,
            Some("White") => Role::White,
            Some("Amber") => Role::Amber,
            Some(_) => Role::Other,
            None => Role::Dimmer,
        },
        "Pan" => if byte == "1" { Role::PanFine } else { Role::Pan },
        "Tilt" => if byte == "1" { Role::TiltFine } else { Role::Tilt },
        "Shutter" => Role::Strobe,
        "Speed" => Role::Speed,
        "Colour" => Role::Macro,
        "Maintenance" if lname.contains("reset") => Role::Reset,
        "Maintenance" | "Effect" => Role::Program,
        _ => Role::Other,
    }
}

fn cap_kind(preset: Option<&str>, text: &str) -> CapKind {
    let t = text.to_lowercase();
    match preset {
        Some("ShutterClose") => return CapKind::Closed,
        Some("ShutterOpen") => return CapKind::Open,
        Some(p) if p.contains("Strobe") || p.starts_with("Pulse") => return CapKind::Strobe,
        _ => {}
    }
    if t.contains("strob") || t.contains("flash") {
        CapKind::Strobe
    } else if t.contains("dimmer") || t.contains("dimming") || t.contains("intensity") || t.contains("0-100") || t.contains("0～100") {
        CapKind::Dimmer
    } else if t.contains("close") || t.contains("blackout") || t == "off" || t.contains("no light") {
        CapKind::Closed
    } else if t.contains("open") || t.contains("switch") || t == "on" || t.contains("full") {
        CapKind::Open
    } else {
        CapKind::Other
    }
}

pub fn parse(text: &str) -> Result<QxfDef, String> {
    // I file QLC+ iniziano con <!DOCTYPE FixtureDefinition>
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(text, opts).map_err(|e| format!("XML non valido: {e}"))?;
    let root = doc.root_element();
    if !root.has_tag_name("FixtureDefinition") {
        return Err("Non è una definizione di fixture QLC+".into());
    }
    let manufacturer = child_text(root, "Manufacturer").unwrap_or("").to_string();
    let model = child_text(root, "Model").unwrap_or("").to_string();
    let kind = child_text(root, "Type").unwrap_or("").to_string();
    let smoke = matches!(kind.as_str(), "Smoke" | "Hazer");

    let mut channels: Vec<QxfChannel> = Vec::new();
    for ch in root.children().filter(|c| c.has_tag_name("Channel")) {
        let name = ch.attribute("Name").unwrap_or("").to_string();
        let group = ch.children().find(|c| c.has_tag_name("Group"));
        let mut role = match ch.attribute("Preset").and_then(role_from_preset) {
            Some(r) => r,
            None => match group {
                Some(g) => role_from_group(g.text().unwrap_or("").trim(), g.attribute("Byte").unwrap_or("0"), child_text(ch, "Colour"), &name),
                None => Role::Other,
            },
        };
        if smoke && matches!(role, Role::Dimmer | Role::Other) && !name.to_lowercase().contains("fan") {
            role = Role::Fog;
        }
        let mut caps: Vec<Cap> = ch
            .children()
            .filter(|c| c.has_tag_name("Capability"))
            .filter_map(|c| {
                let min = c.attribute("Min")?.parse::<u8>().ok()?;
                let max = c.attribute("Max")?.parse::<u8>().ok()?;
                Some(Cap { min, max, kind: cap_kind(c.attribute("Preset"), c.text().unwrap_or("").trim()) })
            })
            .collect();
        // Le fasce servono solo ai canali dimmer/otturatore che fanno più cose
        let useful = matches!(role, Role::Dimmer | Role::Strobe)
            && caps.len() > 1
            && caps.iter().any(|c| c.kind != CapKind::Other);
        if !useful {
            caps.clear();
        }
        channels.push(QxfChannel { name, role, caps });
    }

    let mut modes = Vec::new();
    for m in root.children().filter(|c| c.has_tag_name("Mode")) {
        let mut list: Vec<(usize, String)> = m
            .children()
            .filter(|c| c.has_tag_name("Channel"))
            .filter_map(|c| Some((c.attribute("Number")?.parse().ok()?, c.text()?.trim().to_string())))
            .collect();
        list.sort_by_key(|x| x.0);
        let chs = list
            .into_iter()
            .map(|(_, n)| {
                channels.iter().find(|c| c.name == n).cloned().unwrap_or(QxfChannel { name: n, role: Role::Other, caps: vec![] })
            })
            .collect();
        modes.push(QxfMode { name: m.attribute("Name").unwrap_or("").to_string(), channels: chs });
    }
    if modes.is_empty() {
        return Err("Nessuna modalità nel file".into());
    }

    let focus = root.descendants().find(|c| c.has_tag_name("Focus"));
    let num = |a: &str| focus.and_then(|f| f.attribute(a)).and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0.0);
    Ok(QxfDef { manufacturer, model, kind, modes, pan_max: num("PanMax"), tilt_max: num("TiltMax") })
}

impl QxfDef {
    pub fn title(&self) -> String {
        format!("{} {}", self.manufacturer, self.model).trim().to_string()
    }

    /// Crea la luce nella modalità indicata
    pub fn to_fixture(&self, mode: usize, name: String, address: u16) -> Fixture {
        let m = &self.modes[mode.min(self.modes.len() - 1)];
        let is_fog = m.channels.iter().any(|c| c.role == Role::Fog);
        Fixture {
            name,
            address,
            roles: m.channels.iter().map(|c| c.role).collect(),
            channel_names: m.channels.iter().map(|c| c.name.clone()).collect(),
            caps: m.channels.iter().map(|c| c.caps.clone()).collect(),
            model: format!("{} · {}", self.title(), m.name),
            pan_max: self.pan_max.unwrap_or(540.0),
            tilt_max: self.tilt_max.unwrap_or(270.0),
            aim: [0.0, if is_fog { 90.0 } else { 20.0 }],
            ..Default::default()
        }
    }
}

/// Voce dell'indice della libreria
#[derive(Clone, Debug)]
pub struct LibEntry {
    pub manufacturer: String,
    pub model: String,
    pub kind: String,
    /// "QLC+", "OFL" o "altro"
    pub source: &'static str,
    pub path: std::path::PathBuf,
    /// Testo minuscolo su cui si cerca
    key: String,
}

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("qxf")) {
            out.push(p);
        }
    }
}

/// Legge marca, modello e tipo di tutti i .qxf sotto le cartelle indicate.
/// Lo stesso file (stesso percorso relativo) presente in più cartelle vale solo nella prima.
pub fn scan_library(roots: &[std::path::PathBuf]) -> Vec<LibEntry> {
    let mut seen = std::collections::HashSet::new();
    let mut files = Vec::new();
    for root in roots {
        let mut v = Vec::new();
        walk(root, &mut v);
        for p in v {
            let rel = p.strip_prefix(root).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            if seen.insert(rel.clone()) {
                let source = match rel.split('/').next() {
                    Some("qlcplus") => "QLC+",
                    Some("ofl") => "OFL",
                    _ => "altro",
                };
                files.push((p, source));
            }
        }
    }
    let mut out: Vec<LibEntry> = files
        .into_iter()
        .filter_map(|(path, source)| {
            let text = std::fs::read_to_string(&path).ok()?;
            // Basta l'intestazione: niente parsing XML completo
            let tag = |t: &str| -> String {
                let open = format!("<{t}>");
                text.find(&open)
                    .and_then(|i| {
                        let rest = &text[i + open.len()..];
                        rest.find('<').map(|j| rest[..j].trim().replace("&amp;", "&"))
                    })
                    .unwrap_or_default()
            };
            let (manufacturer, model, kind) = (tag("Manufacturer"), tag("Model"), tag("Type"));
            if model.is_empty() {
                return None;
            }
            let key = format!("{manufacturer} {model} {kind} {source}").to_lowercase();
            Some(LibEntry { manufacturer, model, kind, source, path, key })
        })
        .collect();
    out.sort_by(|a, b| {
        (a.manufacturer.to_lowercase(), a.model.to_lowercase(), a.source).cmp(&(b.manufacturer.to_lowercase(), b.model.to_lowercase(), b.source))
    });
    out
}

/// Voci che contengono tutte le parole cercate
pub fn search<'a>(lib: &'a [LibEntry], query: &str) -> Vec<&'a LibEntry> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    lib.iter().filter(|e| words.iter().all(|w| e.key.contains(w.as_str()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lixada() -> QxfDef {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/qlcplus/Lixada/Lixada-RGBW-LED-Mini-Moving-Head.qxf");
        parse(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn legge_lixada_9_canali() {
        let d = lixada();
        assert_eq!(d.manufacturer, "Lixada");
        let m9 = d.modes.iter().position(|m| m.channels.len() == 9).unwrap();
        let f = d.to_fixture(m9, "Testa".into(), 17);
        use Role::*;
        assert_eq!(f.roles, vec![Pan, Tilt, Dimmer, Red, Green, Blue, White, Speed, Reset]);
        assert_eq!(f.last_channel(), 25);
        assert_eq!(f.pan_max, 540.0);

        // Dimmer a fasce: 0–7 spento, 8–134 dimmer, 135–239 strobo, 240–255 acceso
        let mut dmx = vec![0u8; 192];
        dmx[16 + 3] = 255; // rosso
        dmx[16 + 2] = 5;
        assert_eq!(f.state(&dmx).intensity, 0.0);
        dmx[16 + 2] = 71; // metà della fascia dimmer
        assert!((f.state(&dmx).intensity - 0.5).abs() < 0.02);
        dmx[16 + 2] = 200;
        let s = f.state(&dmx);
        assert_eq!(s.intensity, 1.0);
        assert!(s.strobe > 0.5);
        dmx[16 + 2] = 250;
        let s = f.state(&dmx);
        assert_eq!((s.intensity, s.strobe), (1.0, 0.0));
        assert_eq!(f.channel_label(7), "Pan/Tilt Speed");
    }

    #[test]
    fn legge_tutta_la_libreria() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures");
        let lib = scan_library(&[dir]);
        assert!(lib.len() > 2300, "trovati {}", lib.len());
        assert!(lib.iter().any(|e| e.source == "OFL") && lib.iter().any(|e| e.source == "QLC+"));
        let mut bad = Vec::new();
        for e in &lib {
            match std::fs::read_to_string(&e.path).map_err(|e| e.to_string()).and_then(|t| parse(&t)) {
                Ok(d) => assert!(d.modes.iter().all(|m| !m.channels.is_empty()) || d.modes.is_empty()),
                Err(err) => bad.push(format!("{}: {err}", e.path.display())),
            }
        }
        assert!(bad.is_empty(), "{} file non letti:
{}", bad.len(), bad.join("
"));
        assert!(search(&lib, "lixada moving").len() >= 2);
    }
}
