//! Updates of the kit itself, from its own GitHub releases.
use crate::{github::*, installation::*, *};
use std::path::{Path, PathBuf};

const DEPOT: &str = "Linkatplug/AutoUpdate-Launcher-for-Godot";
const ANCIEN: &str = "ancien";
/// File of a version on GitHub: the number is in its name.
pub fn fichier(version: &str) -> String {
    format!("AutoUpdate-Launcher-for-Godot-{version}.exe")
}

/// Given to the new kit, with the path of the old one, which is still closing.
pub const APRES: &str = "--apres-maj";

#[derive(Clone, Debug, PartialEq)]
pub struct Nouveau {
    pub version: String,
    adresse: String,
    taille: u64,
    sha256: String,
}

fn nombres(v: &str) -> Option<[u64; 3]> {
    let l: Vec<u64> = v.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    l.try_into().ok()
}

/// Reads GitHub's answer. Nothing without a newer number, the right file and its fingerprint.
fn lire(v: &serde_json::Value, ici: &str) -> Option<Nouveau> {
    let version = v["tag_name"].as_str()?.strip_prefix('v')?;
    if v["draft"] == true || v["prerelease"] == true || nombres(version)? <= nombres(ici)? {
        return None;
    }
    let nom = fichier(version);
    let f = v["assets"].as_array()?.iter().find(|a| a["name"] == nom[..] && a["state"] == "uploaded")?;
    let sha256 = f["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let taille = f["size"].as_u64().filter(|t| (1..200 << 20).contains(t))?;
    (sha256.len() == 64).then(|| Nouveau { version: version.into(), adresse: format!("{}/download/v{version}/{nom}", page(DEPOT)), taille, sha256 })
}

/// Only asks for the latest number: nothing about the user or the game is sent.
pub fn chercher() -> Option<Nouveau> {
    lire(&GitHub::new(DEPOT, "").derniere_page().ok()?, env!("CARGO_PKG_VERSION"))
}

pub fn telecharger(n: &Nouveau, suivi: &Suivi) -> Res<Vec<u8>> {
    suivi.phase(2, n.taille);
    let o = obtenir(&n.adresse, n.taille, suivi)?;
    if o.len() as u64 != n.taille || sha256(&o) != n.sha256 {
        return Err(dit!("Le fichier reçu est abîmé. Réessaie.", "The downloaded file is damaged. Try again."));
    }
    Ok(o)
}

/// A number in the file name follows the version; any other name chosen by the user stays.
fn nouveau_nom(ici: &Path, avant: &str, apres: &str) -> PathBuf {
    let nom = ici.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
    let but = ici.with_file_name(nom.replace(&format!("-{avant}"), &format!("-{apres}")));
    if but.exists() { ici.into() } else { but }
}

/// Windows allows renaming a running program: the old kit steps aside for the new one.
/// Whatever fails, the kit that was there stays. Returns the path of the new one.
pub fn remplacer(ici: &Path, o: &[u8], version: &str) -> Res<PathBuf> {
    let ecrire = |e: std::io::Error| dit!("Impossible de remplacer le kit ici ({e}). Mets-le dans un autre dossier, ou retélécharge-le.", "Cannot replace the kit here ({e}). Move it to another folder, or download it again.");
    let but = nouveau_nom(ici, env!("CARGO_PKG_VERSION"), version);
    let (neuf, ancien) = (ici.with_extension("nouveau"), ici.with_extension(ANCIEN));
    let r = std::fs::write(&neuf, o).map_err(ecrire).and_then(|_| {
        // a complete kit carries the empty launcher
        match fabrique::lire_suite(&neuf) {
            Some(l) if o.starts_with(b"MZ") && l.len() == 1 && l[0].starts_with(b"MZ") => Ok(()),
            _ => Err(dit!("Ce fichier n'est pas le kit.", "This file is not the kit.")),
        }
    });
    let r = r.and_then(|_| {
        let _ = std::fs::remove_file(&ancien);
        std::fs::rename(ici, &ancien).map_err(ecrire)?;
        std::fs::rename(&neuf, &but).map_err(|e| {
            let _ = std::fs::rename(&ancien, ici);
            ecrire(e)
        })
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&neuf);
    }
    r.map(|_| but)
}

/// Starts the new kit; puts the old one back when Windows refuses.
pub fn relancer(ici: &Path, neuf: &Path) -> Res<()> {
    let ancien = ici.with_extension(ANCIEN);
    std::process::Command::new(neuf).arg(APRES).arg(&ancien).spawn().map(|_| ()).map_err(|e| {
        let _ = std::fs::remove_file(neuf);
        let _ = std::fs::rename(&ancien, ici);
        dit!("Le nouveau kit ne démarre pas ({e}). L'ancien est toujours là.", "The new kit does not start ({e}). The old one is still here.")
    })
}

/// Removes the previous kit, once it has finished closing.
pub fn ranger() {
    if let Ok(ici) = std::env::current_exe() {
        std::thread::spawn(move || {
            // the old kit may have had another name, but always in this folder
            let dit = std::env::args_os().skip_while(|a| a != APRES).nth(1).map(PathBuf::from);
            let ancien = dit.filter(|p| p.parent() == ici.parent() && p.extension().is_some_and(|e| e == ANCIEN)).unwrap_or(ici.with_extension(ANCIEN));
            for _ in 0..40 {
                if !ancien.exists() || std::fs::remove_file(&ancien).is_ok() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reconnait_une_nouvelle_version() {
        let v = |tag: &str, nom: &str, digest: &str| json!({ "tag_name": tag, "draft": false, "prerelease": false, "assets": [{ "name": nom, "size": 5, "state": "uploaded", "digest": digest }] });
        let bon = format!("sha256:{}", "a".repeat(64));
        assert_eq!(lire(&v("v1.0.10", &fichier("1.0.10"), &bon), "1.0.9").unwrap().version, "1.0.10");
        for (tag, nom, d, ici) in [("v1.0.9", &fichier("1.0.9")[..], &bon[..], "1.0.9"), ("v1.0.8", &fichier("1.0.8"), &bon, "1.0.9"), ("v2.0.0", "other.exe", &bon, "1.0.9"), ("v2.0.0", &fichier("2.0.0"), "", "1.0.9"), ("v2.0.0/../x", &fichier("2.0.0"), &bon, "1.0.9"), ("launcher", &fichier("2.0.0"), &bon, "1.0.9")] {
            assert_eq!(lire(&v(tag, nom, d), ici), None, "{tag} {nom}");
        }
        assert_eq!(lire(&json!({ "message": "rate limit" }), "1.0.0"), None);
    }

    #[test]
    fn remplace_ou_ne_touche_a_rien() {
        let d = std::env::temp_dir().join(format!("aul-maj-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ici = d.join("Kit 1.0.exe");
        std::fs::write(&ici, "old").unwrap();
        let mut o = b"MZ kit".to_vec();
        assert!(remplacer(&ici, &o, "9.0.0").is_err(), "a kit without its launcher is refused");
        assert_eq!((std::fs::read(&ici).unwrap(), std::fs::read_dir(&d).unwrap().count()), (b"old".to_vec(), 1));
        fabrique::ajouter_suite(&mut o, &[b"MZ launcher"]);
        assert_eq!(remplacer(&ici, &o, "9.0.0").unwrap(), ici, "a name without the version stays");
        assert_eq!((std::fs::read(&ici).unwrap(), std::fs::read(ici.with_extension(ANCIEN)).unwrap()), (o, b"old".to_vec()));
        std::fs::write(&ici, "not a program").unwrap();
        assert!(relancer(&ici, &ici).is_err());
        assert_eq!(std::fs::read(&ici).unwrap(), b"old", "the old kit is back");
        // the number in the name follows
        let avec = d.join(fichier(env!("CARGO_PKG_VERSION")));
        std::fs::write(&avec, "old").unwrap();
        let neuf = remplacer(&avec, &std::fs::read(&ici).map(|_| { let mut o = b"MZ kit".to_vec(); fabrique::ajouter_suite(&mut o, &[b"MZ launcher"]); o }).unwrap(), "9.0.0").unwrap();
        assert_eq!(neuf, d.join(fichier("9.0.0")));
        assert!(neuf.exists() && !avec.exists() && avec.with_extension(ANCIEN).exists());
        std::fs::write(&neuf, "not a program").unwrap();
        assert!(relancer(&avec, &neuf).is_err());
        assert!(avec.exists() && !neuf.exists(), "the old kit is back under its own name");
        std::fs::remove_dir_all(d).unwrap();
    }
}
