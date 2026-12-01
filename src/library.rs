//! Librerie di luci: cartelle, versioni e aggiornamento da internet.
//!
//! Fonti:
//! - QLC+ (github.com/mcallegari/qlcplus, resources/fixtures) - Apache 2.0
//! - Open Fixture Library (open-fixture-library.org), esportazione QLC+ - MIT
//!
//! Le copie incluse col programma stanno nella cartella `fixtures` (dentro l'app sul Mac).
//! Gli aggiornamenti vanno nella cartella dell'utente, che ha la precedenza:
//! così non si modifica l'app (sul Mac ne invaliderebbe la firma).
//! Per scaricare si usa il programma `curl` del sistema (presente su macOS e Windows 10+).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

const QLC_REPO: &str = "mcallegari/qlcplus";
const OFL_REPO: &str = "OpenLightingProject/open-fixture-library";
const OFL_ZIP: &str = "https://open-fixture-library.org/download.qlcplus_4.12.2";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct SourceVersion {
    pub commit: String,
    pub date: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Versions {
    #[serde(default)]
    pub qlcplus: SourceVersion,
    #[serde(default)]
    pub ofl: SourceVersion,
}

/// Cartella inclusa col programma
pub fn bundled_dir() -> Option<PathBuf> {
    let mut cands = vec![PathBuf::from("fixtures")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            cands.insert(0, d.join("fixtures"));
            // App per Mac: Luci3D.app/Contents/MacOS/luci3d → Contents/Resources/fixtures
            cands.insert(1, d.join("../Resources/fixtures"));
        }
    }
    cands.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures"));
    cands.into_iter().find(|p| p.is_dir())
}

/// Cartella dell'utente per gli aggiornamenti
pub fn user_dir() -> PathBuf {
    // Per i test: cartella alternativa
    if let Some(d) = std::env::var_os("LUCI3D_DATI") {
        return PathBuf::from(d).join("fixtures");
    }
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Luci3D"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Luci3D"))
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share/luci3d"))
    };
    base.unwrap_or_else(std::env::temp_dir).join("fixtures")
}

/// Cartelle da leggere, in ordine di precedenza (prima l'utente)
pub fn roots() -> Vec<PathBuf> {
    let mut v = vec![user_dir()];
    if let Some(b) = bundled_dir() {
        v.push(b);
    }
    v.retain(|p| p.is_dir());
    v
}

fn read_versions(dir: &Path) -> Option<Versions> {
    serde_json::from_str(&std::fs::read_to_string(dir.join("versioni.json")).ok()?).ok()
}

/// Versioni installate: per ogni fonte la più recente tra utente e copia inclusa
pub fn installed() -> Versions {
    let user = read_versions(&user_dir()).unwrap_or_default();
    let bundled = bundled_dir().and_then(|d| read_versions(&d)).unwrap_or_default();
    let pick = |u: SourceVersion, b: SourceVersion| if u.date > b.date { u } else { b };
    Versions { qlcplus: pick(user.qlcplus, bundled.qlcplus), ofl: pick(user.ofl, bundled.ofl) }
}

fn save_user_versions(v: &Versions) -> Result<(), String> {
    let d = user_dir();
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    std::fs::write(d.join("versioni.json"), serde_json::to_string_pretty(v).unwrap()).map_err(|e| e.to_string())
}

/// Data leggibile "gg/mm/aaaa" da "aaaa-mm-ggT…"
pub fn short_date(iso: &str) -> String {
    let d = iso.get(..10).unwrap_or("");
    let p: Vec<&str> = d.split('-').collect();
    if p.len() == 3 {
        format!("{}/{}/{}", p[2], p[1], p[0])
    } else {
        "?".into()
    }
}

// ---------- rete (curl di sistema) ----------

pub(crate) fn curl() -> Command {
    let mut c = Command::new("curl");
    c.args(["-sS", "-L", "--fail", "-m", "120", "-A", "Luci3D"]);
    // Su Windows schannel fallisce se il server di revoca dei certificati non risponde
    if cfg!(windows) {
        c.arg("--ssl-no-revoke");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // nessuna finestra di console
    }
    c
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    let out = curl().arg(url).output().map_err(|e| format!("curl non disponibile: {e}"))?;
    if !out.status.success() {
        return Err(format!("Download non riuscito ({url}): {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

pub(crate) fn get_json(url: &str) -> Result<serde_json::Value, String> {
    serde_json::from_slice(&get(url)?).map_err(|e| format!("Risposta non valida da {url}: {e}"))
}

/// Ultima modifica dei file di una fonte (commit, data)
fn latest(repo: &str, path: &str) -> Result<SourceVersion, String> {
    let v = get_json(&format!("https://api.github.com/repos/{repo}/commits?path={path}&per_page=1"))?;
    let c = v.get(0).ok_or("Nessun commit trovato")?;
    Ok(SourceVersion {
        commit: c["sha"].as_str().unwrap_or("").to_string(),
        date: c["commit"]["committer"]["date"].as_str().unwrap_or("").to_string(),
    })
}

#[derive(Clone, Debug)]
pub struct CheckResult {
    pub installed: Versions,
    pub remote: Versions,
}

impl CheckResult {
    pub fn qlc_new(&self) -> bool {
        !self.remote.qlcplus.commit.is_empty() && self.remote.qlcplus.commit != self.installed.qlcplus.commit
    }
    pub fn ofl_new(&self) -> bool {
        !self.remote.ofl.commit.is_empty() && self.remote.ofl.commit != self.installed.ofl.commit
    }
}

pub fn check() -> Result<CheckResult, String> {
    Ok(CheckResult {
        installed: installed(),
        remote: Versions { qlcplus: latest(QLC_REPO, "resources/fixtures")?, ofl: latest(OFL_REPO, "fixtures")? },
    })
}

// ---------- SHA-1 (per confrontare i file con quelli di GitHub) ----------

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

/// Identificativo git di un file ("blob <lunghezza>\0" + contenuto)
pub fn git_blob_sha(data: &[u8]) -> String {
    let mut v = format!("blob {}\0", data.len()).into_bytes();
    v.extend_from_slice(data);
    sha1(&v).iter().map(|b| format!("{b:02x}")).collect()
}

fn crlf_to_lf(d: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(d.len());
    for (i, &b) in d.iter().enumerate() {
        if !(b == b'\r' && d.get(i + 1) == Some(&b'\n')) {
            out.push(b);
        }
    }
    out
}

// ---------- aggiornamento ----------

/// Aggiorna la libreria QLC+ scaricando solo i file nuovi o cambiati.
/// `progress` riceve messaggi da mostrare. Restituisce quanti file sono stati scaricati.
pub fn update_qlcplus(target: &SourceVersion, progress: &dyn Fn(String)) -> Result<usize, String> {
    progress("QLC+: elenco dei file…".into());
    let res = get_json(&format!("https://api.github.com/repos/{QLC_REPO}/contents/resources?ref={}", target.commit))?;
    let tree_sha = res
        .as_array()
        .and_then(|a| a.iter().find(|e| e["name"] == "fixtures"))
        .and_then(|e| e["sha"].as_str())
        .ok_or("Cartella fixtures non trovata su GitHub")?
        .to_string();
    let tree = get_json(&format!("https://api.github.com/repos/{QLC_REPO}/git/trees/{tree_sha}?recursive=1"))?;
    let entries = tree["tree"].as_array().ok_or("Elenco file non valido")?;

    let user = user_dir().join("qlcplus");
    let bundled = bundled_dir().map(|b| b.join("qlcplus"));
    let mut todo: Vec<(String, PathBuf)> = Vec::new();
    for e in entries {
        let (Some(path), Some(sha)) = (e["path"].as_str(), e["sha"].as_str()) else { continue };
        if e["type"] != "blob" || !path.ends_with(".qxf") || path.contains("..") {
            continue;
        }
        let local = [Some(user.join(path)), bundled.as_ref().map(|b| b.join(path))]
            .into_iter()
            .flatten()
            .find(|p| p.is_file());
        // Su Windows i file possono avere gli a capo CRLF: si confronta anche la versione con LF
        let same = local
            .and_then(|p| std::fs::read(p).ok())
            .map(|d| git_blob_sha(&d) == sha || git_blob_sha(&crlf_to_lf(&d)) == sha)
            .unwrap_or(false);
        if !same {
            let url = format!("https://raw.githubusercontent.com/{QLC_REPO}/{}/resources/fixtures/{path}", target.commit);
            todo.push((url, user.join(path)));
        }
    }

    // Scarica a gruppi con una sola chiamata a curl per gruppo
    let total = todo.len();
    for (i, group) in todo.chunks(40).enumerate() {
        progress(format!("QLC+: scaricati {} di {total} file…", i * 40));
        let mut c = curl();
        c.arg("--create-dirs");
        for (url, dest) in group {
            c.arg(url).arg("-o").arg(dest);
        }
        let out = c.output().map_err(|e| format!("curl non disponibile: {e}"))?;
        if !out.status.success() {
            return Err(format!("Download non riuscito: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    let mut v = read_versions(&user_dir()).unwrap_or_default();
    v.qlcplus = target.clone();
    save_user_versions(&v)?;
    Ok(total)
}

/// Aggiorna Open Fixture Library (un unico zip di circa 3 MB). Restituisce i modelli installati.
pub fn update_ofl(target: &SourceVersion, progress: &dyn Fn(String)) -> Result<usize, String> {
    progress("Open Fixture Library: download…".into());
    let tmp = std::env::temp_dir().join(format!("luci3d_ofl_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let zip = tmp.join("ofl.zip");
    let out = curl().arg(OFL_ZIP).arg("-o").arg(&zip).output().map_err(|e| format!("curl non disponibile: {e}"))?;
    if !out.status.success() {
        return Err(format!("Download OFL non riuscito: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    progress("Open Fixture Library: estrazione…".into());
    // macOS: ditto; Windows 10+: tar (bsdtar legge anche gli zip). Percorsi relativi: niente "C:".
    let mut ex = if cfg!(target_os = "macos") {
        let mut c = Command::new("ditto");
        c.args(["-x", "-k", "ofl.zip", "estratti"]);
        c
    } else {
        std::fs::create_dir_all(tmp.join("estratti")).map_err(|e| e.to_string())?;
        let mut c = Command::new("tar");
        c.args(["-xf", "ofl.zip", "-C", "estratti"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // nessuna finestra di console
        }
        c
    };
    let st = ex.current_dir(&tmp).output().map_err(|e| format!("Estrazione non riuscita: {e}"))?;
    if !st.status.success() {
        return Err(format!("Estrazione non riuscita: {}", String::from_utf8_lossy(&st.stderr).trim()));
    }
    let src = tmp.join("estratti").join("fixtures");
    let dest = user_dir().join("ofl");
    let mut n = 0;
    let files: Vec<PathBuf> = std::fs::read_dir(&src)
        .map_err(|e| format!("Contenuto dello zip inatteso: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("qxf"))
        .collect();
    if files.is_empty() {
        return Err("Lo zip di OFL non contiene modelli".into());
    }
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    for p in files {
        if let Some(name) = p.file_name() {
            std::fs::copy(&p, dest.join(name)).map_err(|e| e.to_string())?;
            n += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&tmp);
    let mut v = read_versions(&user_dir()).unwrap_or_default();
    v.ofl = target.clone();
    save_user_versions(&v)?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_e_id_git() {
        let hex = |b: [u8; 20]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        assert_eq!(hex(sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        // `git hash-object` di "hello\n"
        assert_eq!(git_blob_sha(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
        assert_eq!(short_date("2026-10-03T13:51:01Z"), "03/10/2026");
    }

    #[test]
    fn versioni_incluse() {
        let v = read_versions(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")).unwrap();
        assert_eq!(v.qlcplus.commit.len(), 40);
        assert!(v.ofl.date.starts_with("2026"));
    }

    /// Prova reale con internet (scrive in una cartella temporanea):
    /// LUCI3D_DATI=<cartella> cargo test -- --ignored rete
    #[test]
    #[ignore]
    fn rete_controllo_e_aggiornamento() {
        assert!(std::env::var_os("LUCI3D_DATI").is_some(), "imposta LUCI3D_DATI");
        let r = check().unwrap();
        assert_eq!(r.remote.qlcplus.commit.len(), 40);
        println!("QLC+ {} · OFL {}", r.remote.qlcplus.date, r.remote.ofl.date);
        // Con la libreria inclusa aggiornata, nessun file QLC+ deve risultare diverso
        let n = update_qlcplus(&r.remote.qlcplus, &|m| println!("{m}")).unwrap();
        println!("QLC+ file scaricati: {n}");
        assert!(n < 20, "troppi file diversi: confronto SHA sbagliato?");
        let m = update_ofl(&r.remote.ofl, &|m| println!("{m}")).unwrap();
        println!("OFL modelli: {m}");
        assert!(m > 500);
        assert_eq!(read_versions(&user_dir()).unwrap().ofl, r.remote.ofl);
    }
}
