//! Reads a Godot project and exports it. Nothing in the project is changed, except the Windows
//! export preset when the user asks the kit to create it.
use crate::*;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

const SANS_FENETRE: u32 = 0x0800_0000;

#[derive(Clone, Default, Debug)]
pub struct Analyse {
    pub nom: String,
    pub version: String,
    /// "4.8", from the project features
    pub godot: String,
    pub icone: Option<Vec<u8>>,
    pub modele: Option<Modele>,
}

/// Windows export preset.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Modele {
    pub nom: String,
    pub sortie: Option<PathBuf>,
}

/// Value of `key="..."` in a Godot config file, inside one section.
fn valeur(t: &str, section: &str, cle: &str) -> Option<String> {
    let mut ici = section.is_empty();
    for l in t.lines() {
        if let Some(s) = l.strip_prefix('[') {
            ici = s.trim_end().trim_end_matches(']') == section;
        } else if ici {
            if let Some(v) = l.strip_prefix(cle).and_then(|r| r.strip_prefix('=')) {
                let v = v.trim();
                return Some(v.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(v).replace("\\\"", "\"").replace("\\\\", "\\"));
            }
        }
    }
    None
}

/// Accepts the project folder, project.godot itself, or a folder that contains the project one level down.
pub fn trouver_projet(p: &Path) -> Res<PathBuf> {
    let d = if p.is_file() { p.parent().unwrap_or(p) } else { p };
    if d.join("project.godot").is_file() {
        return Ok(d.into());
    }
    let mut l: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("project.godot").is_file()).collect();
    match l.len() {
        1 => Ok(l.remove(0)),
        0 => Err(dit!("Il n'y a pas de project.godot dans ce dossier. Choisis celui que tu ouvres dans Godot.", "There is no project.godot in this folder. Pick the one you open in Godot.")),
        n => {
            l.sort();
            let noms = l.iter().take(4).filter_map(|p| p.file_name()).map(|n| n.to_string_lossy()).collect::<Vec<_>>().join(", ") + if n > 4 { "…" } else { "" };
            Err(dit!("Il y a {n} projets Godot dans ce dossier : {noms}. Choisis le bon.", "There are {n} Godot projects in this folder: {noms}. Pick the right one."))
        }
    }
}

/// What helps the author recognise the right copy of the game.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Details {
    pub scenes: usize,
    pub scripts: usize,
    /// Last file worked on, and when
    pub dernier: String,
    pub modifie: u64,
    /// Another copy of the same game next to this one, changed later
    pub plus_recent: Option<(String, u64)>,
}

pub fn details(dossier: &Path) -> Details {
    let mut d = Details::default();
    let (mut pile, mut vus) = (vec![dossier.to_path_buf()], 0);
    while let Some(p) = pile.pop() {
        for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
            vus += 1;
            if vus > 100_000 {
                return d;
            }
            let nom = e.file_name().to_string_lossy().to_string();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !nom.starts_with('.') {
                pile.push(e.path());
            }
            let ext = nom.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            // only what the author writes: Godot rewrites its own files at every start
            if !t.is_file() || !["tscn", "scn", "gd", "cs", "tres", "gdshader"].contains(&&ext[..]) {
                continue;
            }
            d.scenes += (ext == "tscn" || ext == "scn") as usize;
            d.scripts += (ext == "gd" || ext == "cs") as usize;
            let quand = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |m| m.as_secs());
            if quand > d.modifie {
                (d.modifie, d.dernier) = (quand, nom);
            }
        }
    }
    d
}

/// Same thing, and a look at the folders next to it.
pub fn details_et_voisins(dossier: &Path) -> Details {
    let nom = |p: &Path| std::fs::read_to_string(p.join("project.godot")).ok().and_then(|t| valeur(&t, "application", "config/name"));
    let mut d = details(dossier);
    let Some(ici) = nom(dossier) else { return d };
    let voisins = dossier.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p != dossier && nom(p).as_ref() == Some(&ici));
    d.plus_recent = voisins.take(20).map(|p| (p.file_name().unwrap_or_default().to_string_lossy().to_string(), details(&p).modifie)).filter(|v| v.1 > d.modifie + 60).max_by_key(|v| v.1);
    d
}

pub fn analyser(dossier: &Path) -> Res<Analyse> {
    let t = std::fs::read_to_string(dossier.join("project.godot")).map_err(|e| format!("project.godot : {e}"))?;
    if valeur(&t, "", "config_version").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) < 5 {
        return Err(dit!("Ce jeu est fait avec Godot 3. Le kit demande Godot 4.", "This game uses Godot 3. The kit needs Godot 4."));
    }
    let nom = valeur(&t, "application", "config/name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| dossier.file_name().map_or("Jeu".into(), |n| n.to_string_lossy().to_string()));
    let godot = valeur(&t, "application", "config/features").and_then(|f| f.split('"').find(|m| m.starts_with("4.")).map(str::to_string)).unwrap_or_default();
    let icone = valeur(&t, "application", "config/icon").and_then(|i| lire_icone(dossier, &i));
    Ok(Analyse { nom, version: valeur(&t, "application", "config/version").unwrap_or_default(), godot, icone, modele: modele(dossier) })
}

/// GitHub repository of the project, read from its git settings: "owner/repo".
pub fn depot_git(dossier: &Path) -> Option<String> {
    let g = dossier.ancestors().map(|d| d.join(".git")).find(|g| g.exists())?;
    let config = if g.is_dir() {
        g.join("config")
    } else {
        // worktree: .git is a small file that points to the real folder
        let t = std::fs::read_to_string(&g).ok()?;
        let d = g.parent()?.join(t.trim().strip_prefix("gitdir:")?.trim());
        let commun = std::fs::read_to_string(d.join("commondir")).map_or(d.clone(), |c| d.join(c.trim()));
        commun.join("config")
    };
    let (mut ici, mut premier) = (String::new(), None);
    for l in std::fs::read_to_string(config).ok()?.lines().map(str::trim) {
        if l.starts_with('[') {
            ici = l.into();
        } else if let Some(u) = l.strip_prefix("url").and_then(|u| u.trim_start().strip_prefix('=')).filter(|u| ici.starts_with("[remote") && u.contains("github.com")) {
            let d = crate::github::lire_depot(u);
            if ici == "[remote \"origin\"]" {
                return d;
            }
            premier = premier.or(d);
        }
    }
    premier
}

/// Icon as PNG, JPEG or WebP bytes. For an SVG, uses the picture Godot already imported.
fn lire_icone(dossier: &Path, i: &str) -> Option<Vec<u8>> {
    let r = dossier.join(i.strip_prefix("res://")?);
    let bonne = |o: Vec<u8>| image::load_from_memory(&o).is_ok().then_some(o);
    if let Some(o) = std::fs::read(&r).ok().and_then(bonne) {
        return Some(o);
    }
    let import = std::fs::read_to_string(format!("{}.import", r.display())).ok()?;
    let c = valeur(&import, "remap", "path").or_else(|| valeur(&import, "remap", "path.s3tc"))?;
    let o = std::fs::read(dossier.join(c.strip_prefix("res://")?)).ok()?;
    // a .ctex is a short header followed by a PNG or WebP picture
    let debut = o.windows(4).take(200).position(|w| w == b"RIFF" || w == b"\x89PNG")?;
    bonne(o[debut..].to_vec())
}

/// Pictures the author keeps in the game folder: `launcher/icon.png` and `launcher/background.png`.
#[derive(Default)]
pub struct Images {
    pub icone: Option<Vec<u8>>,
    pub fond: Option<Vec<u8>>,
    /// Fingerprints of the files last taken: icon, background
    pub vues: [String; 2],
    pub erreur: Option<String>,
}

fn image_lanceur(dossier: &Path, nom: &str) -> Option<PathBuf> {
    let mut l: Vec<_> = std::fs::read_dir(dossier.join("launcher")).ok()?.flatten().map(|e| e.path()).filter(|p| {
        // Windows hides extensions, so "icon.png.png" is a common accident
        let n = p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
        p.is_file() && n.split('.').next() == Some(nom) && [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| n.ends_with(e))
    }).collect();
    l.sort();
    l.into_iter().next()
}

/// Reads those pictures, leaving out the ones already taken: a choice made in the kit stays
/// until the file itself changes.
pub fn images(dossier: &Path, vues: [String; 2]) -> Images {
    let mut r = Images { vues, ..Default::default() };
    let mut lire = |k: usize, nom: &str, preparer: fn(&[u8]) -> Res<Vec<u8>>| {
        let p = image_lanceur(dossier, nom)?;
        let lu = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|o| {
            let h = sha256(&o);
            Ok(if h == r.vues[k] { None } else { Some((preparer(&o)?, h)) })
        });
        match lu {
            Ok(n) => n.map(|(o, h)| {
                r.vues[k] = h;
                o
            }),
            Err(e) => {
                r.erreur = Some(format!("launcher/{} : {e}", p.file_name()?.to_string_lossy()));
                None
            }
        }
    };
    let icone = lire(0, "icon", crate::fabrique::preparer_icone);
    let fond = lire(1, "background", crate::fabrique::preparer_fond);
    Images { icone, fond, ..r }
}

pub fn modele(dossier: &Path) -> Option<Modele> {
    let t = std::fs::read_to_string(dossier.join("export_presets.cfg")).ok()?;
    let l: Vec<Modele> = (0..50).filter_map(|i| {
        let s = format!("preset.{i}");
        if valeur(&t, &s, "platform")? != "Windows Desktop" {
            return None;
        }
        let sortie = valeur(&t, &s, "export_path").filter(|p| p.to_lowercase().ends_with(".exe")).map(|p| dossier.join(p));
        Some(Modele { nom: valeur(&t, &s, "name")?, sortie })
    }).collect();
    l.first().cloned()
}

/// Adds a Windows preset, keeping the existing ones.
pub fn creer_modele(dossier: &Path) -> Res<()> {
    let p = dossier.join("export_presets.cfg");
    let mut t = std::fs::read_to_string(&p).unwrap_or_default();
    let n = (0..).find(|i| !t.contains(&format!("[preset.{i}]"))).unwrap();
    if !t.is_empty() && !t.ends_with('\n') {
        t.push('\n');
    }
    t += &format!("\n[preset.{n}]\n\nname=\"Windows Desktop\"\nplatform=\"Windows Desktop\"\nrunnable=true\ndedicated_server=false\ncustom_features=\"\"\nexport_filter=\"all_resources\"\ninclude_filter=\"\"\nexclude_filter=\"\"\nexport_path=\"\"\n\n[preset.{n}.options]\n\nbinary_format/embed_pck=false\nbinary_format/architecture=\"x86_64\"\n");
    std::fs::write(&p, t.trim_start()).map_err(|e| format!("export_presets.cfg : {e}"))
}

// ---------------------------------------------------------------- finding Godot
fn est_godot(p: &Path) -> bool {
    let n = p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
    n.starts_with("godot") && n.ends_with(".exe") && !n.contains("console") && !n.contains("_v3") && p.is_file()
}

/// Godot already open on this PC.
fn ouvert() -> Option<PathBuf> {
    use windows_sys::Win32::{Foundation::*, System::Diagnostics::ToolHelp::*, System::Threading::*};
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let (mut suite, mut trouve) = (Process32FirstW(h, &mut e), None);
        while suite != 0 && trouve.is_none() {
            let n = String::from_utf16_lossy(&e.szExeFile).to_lowercase();
            if n.starts_with("godot") {
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                if !p.is_null() {
                    let (mut b, mut t) = ([0u16; 1024], 1024u32);
                    if QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut t) != 0 {
                        trouve = Some(PathBuf::from(String::from_utf16_lossy(&b[..t as usize]))).filter(|p| est_godot(p));
                    }
                    CloseHandle(p);
                }
            }
            suite = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
        trouve
    }
}

/// Windows remembers the name of every program started by the user: Godot can live in any folder.
fn deja_lance() -> Vec<PathBuf> {
    let r = Command::new("reg").args(["query", r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache"]).creation_flags(SANS_FENETRE).output();
    let t = r.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    t.lines().filter_map(|l| l.trim().split_once(".FriendlyAppName")).map(|(p, _)| PathBuf::from(p)).filter(|p| est_godot(p)).collect()
}

/// Known, running, already started, then the usual places.
pub fn trouver_godot(voulue: &str, connus: Vec<PathBuf>) -> Option<PathBuf> {
    let mut l: Vec<PathBuf> = connus.into_iter().filter(|p| p.is_file()).chain(ouvert()).chain(deja_lance()).collect();
    let mut lieux: Vec<PathBuf> = [dirs::download_dir(), dirs::desktop_dir(), dirs::document_dir(), dirs::data_local_dir().map(|d| d.join("Programs"))].into_iter().flatten().collect();
    for d in ["C:\\", "D:\\", "E:\\", "F:\\", "C:\\Program Files", "C:\\Program Files (x86)\\Steam\\steamapps\\common"] {
        lieux.push(d.into());
    }
    for d in lieux {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if est_godot(&p) {
                l.push(p);
            } else if e.file_name().to_string_lossy().to_lowercase().contains("godot") && p.is_dir() {
                l.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| est_godot(p)));
            }
        }
    }
    if voulue.is_empty() {
        return l.into_iter().next();
    }
    l.iter().find(|p| p.to_string_lossy().contains(&format!("v{voulue}"))).or(l.first()).cloned()
}

/// "4.8.stable" or "4.8.stable.mono", as used for the template folder.
pub fn version_godot(exe: &Path) -> Res<String> {
    let s = attendre(Command::new(exe).args(["--headless", "--version"]), Duration::from_secs(25), &AtomicBool::new(false))?.1;
    let l = s.lines().map(str::trim).rfind(|l| l.starts_with(|c: char| c.is_ascii_digit())).ok_or(dit!("Ce programme n'est pas Godot.", "This program is not Godot."))?.to_string();
    let v: Vec<&str> = l.split('.').take_while(|m| !["official", "custom_build", "gentoo", "arch_linux"].contains(m)).collect();
    if !l.starts_with('4') {
        return Err(dit!("C'est Godot {}. Le kit demande Godot 4.", "This is Godot {}. The kit needs Godot 4.", v.join(".")));
    }
    Ok(v.join("."))
}

/// Export templates are a separate download inside Godot.
pub fn modeles_presents(exe: &Path, version: &str) -> bool {
    let seul = exe.parent().map(|p| p.join("editor_data/export_templates"));
    [dirs::data_dir().map(|d| d.join("Godot/export_templates")), seul].into_iter().flatten().any(|d| d.join(version).join("windows_release_x86_64.exe").is_file())
}

// ---------------------------------------------------------------- exporting
fn attendre(c: &mut Command, max: Duration, arret: &AtomicBool) -> Res<(bool, String)> {
    let mut e = c.creation_flags(SANS_FENETRE).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Godot : {e}"))?;
    let (mut a, mut b) = (e.stdout.take().unwrap(), e.stderr.take().unwrap());
    let lire = std::thread::spawn(move || {
        let mut o = vec![];
        let _ = a.read_to_end(&mut o);
        o
    });
    let lire2 = std::thread::spawn(move || {
        let mut o = vec![];
        let _ = b.read_to_end(&mut o);
        o
    });
    let debut = std::time::Instant::now();
    let bon = loop {
        if let Some(s) = e.try_wait().map_err(|e| e.to_string())? {
            break s.success();
        }
        if arret.load(Relaxed) || debut.elapsed() > max {
            let _ = e.kill();
            let _ = e.wait();
            return Err(if arret.load(Relaxed) { installation::ARRET.into() } else { dit!("Godot ne répond plus.", "Godot stopped responding.") });
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let t = [lire.join().unwrap_or_default(), lire2.join().unwrap_or_default()].concat();
    Ok((bon, String::from_utf8_lossy(&t).to_string()))
}

/// Exports into an empty folder. Godot must be the version of the project.
pub fn exporter(godot: &Path, projet: &Path, modele: &str, but: &Path, arret: &AtomicBool) -> Res<()> {
    let d = but.parent().unwrap();
    let _ = std::fs::remove_dir_all(d);
    std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let (bon, t) = attendre(Command::new(godot).arg("--headless").arg("--path").arg(projet).arg("--export-release").arg(modele).arg(but), Duration::from_secs(1800), arret)?;
    if !bon || !but.is_file() {
        return Err(expliquer(&t));
    }
    Ok(())
}

/// Turns Godot's log into one useful sentence.
fn expliquer(t: &str) -> String {
    let b = t.to_lowercase();
    if b.contains("no export template found") || b.contains("export templates") && b.contains("missing") {
        return dit!("Il manque les modèles d'exportation. Dans Godot : Éditeur, puis Gérer les modèles d'exportation.", "Export templates are missing. In Godot: Editor, then Manage Export Templates.");
    }
    if b.contains("invalid export preset name") {
        return dit!("Le préréglage d'exportation Windows a disparu du projet.", "The Windows export preset is gone from the project.");
    }
    let l = t.lines().map(str::trim).find(|l| l.contains("SCRIPT ERROR") || l.contains("Parse Error")).or_else(|| t.lines().map(str::trim).find(|l| l.starts_with("ERROR:"))).unwrap_or("");
    dit!("Godot n'a pas réussi à exporter le jeu. {}", "Godot could not export the game. {}", l.chars().take(220).collect::<String>()).trim().into()
}

/// Files that make the game, as (path in the version, path on disk). `tout`: the folder holds only the export.
pub fn fichiers_du_jeu(exe: &Path, programme: &str, tout: bool) -> Res<Vec<(String, PathBuf)>> {
    let d = exe.parent().ok_or("exe")?;
    let tige = exe.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let nouvelle = programme.trim_end_matches(".exe");
    let mut l = vec![(programme.to_string(), exe.to_path_buf())];
    let mut e: Vec<_> = std::fs::read_dir(d).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    e.sort();
    for p in e {
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        let b = n.to_lowercase();
        if p == exe || b.ends_with(".console.exe") || b.ends_with(".pdb") || b.ends_with(".tmp") {
            continue;
        }
        if n == format!("{tige}.pck") {
            l.push((format!("{nouvelle}.pck"), p));
        } else if p.is_dir() {
            if tout || b.starts_with("data_") {
                lister(&p, &n, &mut l)?;
            }
        } else if tout || b.ends_with(".dll") {
            l.push((n, p));
        }
    }
    if let Some((n, _)) = l.iter().find(|(n, _)| !chemin_sur(n)) {
        return Err(dit!("Le nom du fichier « {n} » pose problème. Utilise des lettres sans accent.", "The file name “{n}” is a problem. Use plain letters."));
    }
    Ok(l)
}

fn lister(d: &Path, prefixe: &str, l: &mut Vec<(String, PathBuf)>) -> Res<()> {
    let mut e: Vec<_> = std::fs::read_dir(d).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).collect();
    e.sort();
    for p in e {
        let n = format!("{prefixe}/{}", p.file_name().unwrap().to_string_lossy());
        if p.is_dir() {
            lister(&p, &n, l)?;
        } else {
            l.push((n, p));
        }
    }
    Ok(())
}

/// Date and size of an export made from Godot, to notice a new one.
pub fn empreinte_export(exe: &Path) -> Option<(u64, u64)> {
    let mut r = (0, 0);
    for p in [exe.to_path_buf(), exe.with_extension("pck")] {
        if let Ok(m) = std::fs::metadata(&p) {
            r.0 = r.0.max(m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as u64);
            r.1 += m.len();
        }
    }
    exe.is_file().then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lit_un_projet() {
        let d = std::env::temp_dir().join(format!("aul-projet-{}", std::process::id()));
        std::fs::create_dir_all(d.join("jeu")).unwrap();
        std::fs::write(d.join("jeu/project.godot"), "; Engine\nconfig_version=5\n\n[application]\n\nconfig/name=\"L'\\\"île\\\"\"\nconfig/version=\"0.2\"\nconfig/features=PackedStringArray(\"4.3\", \"Forward Plus\")\n").unwrap();
        let p = trouver_projet(&d).unwrap();
        let a = analyser(&p).unwrap();
        assert_eq!((a.nom.as_str(), a.version.as_str(), a.godot.as_str(), a.modele), ("L'\"île\"", "0.2", "4.3", None));
        std::fs::write(p.join("export_presets.cfg"), "[preset.0]\n\nname=\"Web\"\nplatform=\"Web\"\n").unwrap();
        assert_eq!(modele(&p), None);
        creer_modele(&p).unwrap();
        assert_eq!(modele(&p).unwrap().nom, "Windows Desktop");
        assert!(std::fs::read_to_string(p.join("export_presets.cfg")).unwrap().contains("[preset.1]"));
        assert_eq!(depot_git(&p), None);
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::write(d.join(".git/config"), "[core]\n\tbare = false\n[remote \"fork\"]\n\turl = https://github.com/Other/fork.git\n[remote \"origin\"]\n\turl = https://me:secret@github.com/Moi/mon-jeu.git\n").unwrap();
        assert_eq!(depot_git(&p).as_deref(), Some("Moi/mon-jeu"), "found from a sub-folder, without the password");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn reconnait_la_bonne_copie() {
        let d = std::env::temp_dir().join(format!("aul-copies-{}", std::process::id()));
        let ecrire = |f: &str, t: &str, age: u64| {
            let p = d.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, t).unwrap();
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        };
        let projet = |n: &str| format!("config_version=5\n[application]\nconfig/name=\"{n}\"\n");
        for (c, n, age) in [("v1", "Lantern", 9000), ("v2", "Lantern", 5000), ("other", "Another", 10)] {
            ecrire(&format!("{c}/project.godot"), &projet(n), age);
            ecrire(&format!("{c}/main.tscn"), "", age + 50);
            ecrire(&format!("{c}/scripts/player.gd"), "", age);
            ecrire(&format!("{c}/.godot/cache.gd"), "", 0);
        }
        let v1 = details_et_voisins(&d.join("v1"));
        assert_eq!((v1.scenes, v1.scripts, v1.dernier.as_str()), (1, 1, "player.gd"), "Godot's own folder does not count");
        assert_eq!(v1.plus_recent.unwrap().0, "v2", "another game is not a copy");
        assert_eq!(details_et_voisins(&d.join("v2")).plus_recent, None);
        let e = trouver_projet(&d).unwrap_err();
        assert!(e.contains("other, v1, v2"), "{e}");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn trouve_les_images() {
        let d = std::env::temp_dir().join(format!("aul-images-{}", std::process::id()));
        assert!(images(&d, Default::default()).fond.is_none(), "no launcher folder");
        std::fs::create_dir_all(d.join("launcher")).unwrap();
        let ecrire = |n: &str, l: u32, h: u32, c: u8| image::RgbImage::from_pixel(l, h, image::Rgb([c, 90, 54])).save(d.join("launcher").join(n)).unwrap();
        ecrire("Icon.png.png", 512, 512, 200);
        ecrire("background.jpg", 2400, 1350, 200);
        std::fs::write(d.join("launcher/background.jpg.import"), "[remap]").unwrap();
        std::fs::write(d.join("launcher/background_old.png"), "x").unwrap();
        let i = images(&d, Default::default());
        assert_eq!(image::load_from_memory(&i.icone.unwrap()).unwrap().width(), 256);
        assert_eq!(image::load_from_memory(&i.fond.unwrap()).unwrap().width(), 1920);
        assert_eq!(i.erreur, None);
        ecrire("background.jpg", 1920, 1080, 10);
        let j = images(&d, i.vues.clone());
        assert!(j.icone.is_none() && j.fond.is_some(), "only the changed picture is taken again");
        std::fs::write(d.join("launcher/background.jpg"), "not a picture").unwrap();
        let k = images(&d, j.vues.clone());
        assert!(k.fond.is_none() && k.erreur.unwrap().contains("background.jpg") && k.vues == j.vues);
        std::fs::remove_dir_all(d).unwrap();
    }
}
