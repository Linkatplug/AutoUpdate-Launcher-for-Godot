//! Updates of the kit itself, from its own GitHub releases.
use crate::{github::*, installation::*, *};
use std::path::Path;

const DEPOT: &str = "Linkatplug/AutoUpdate-Launcher-for-Godot";
const FICHIER: &str = "AutoUpdate-Launcher-for-Godot.exe";
const ANCIEN: &str = "ancien";
/// Given to the new kit: the old one is still closing.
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
    let f = v["assets"].as_array()?.iter().find(|a| a["name"] == FICHIER && a["state"] == "uploaded")?;
    let sha256 = f["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let taille = f["size"].as_u64().filter(|t| (1..200 << 20).contains(t))?;
    (sha256.len() == 64).then(|| Nouveau { version: version.into(), adresse: format!("{}/download/v{version}/{FICHIER}", page(DEPOT)), taille, sha256 })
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

/// Windows allows renaming a running program: the old kit steps aside for the new one.
/// Whatever fails, the kit that was there stays.
pub fn remplacer(ici: &Path, o: &[u8]) -> Res<()> {
    let ecrire = |e: std::io::Error| dit!("Impossible de remplacer le kit ici ({e}). Mets-le dans un autre dossier, ou retélécharge-le.", "Cannot replace the kit here ({e}). Move it to another folder, or download it again.");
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
        std::fs::rename(&neuf, ici).map_err(|e| {
            let _ = std::fs::rename(&ancien, ici);
            ecrire(e)
        })
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&neuf);
    }
    r
}

/// Starts the new kit; puts the old one back when Windows refuses.
pub fn relancer(ici: &Path) -> Res<()> {
    std::process::Command::new(ici).arg(APRES).spawn().map(|_| ()).map_err(|e| {
        let _ = std::fs::remove_file(ici);
        let _ = std::fs::rename(ici.with_extension(ANCIEN), ici);
        dit!("Le nouveau kit ne démarre pas ({e}). L'ancien est toujours là.", "The new kit does not start ({e}). The old one is still here.")
    })
}

/// Removes the previous kit, once it has finished closing.
pub fn ranger() {
    if let Ok(ici) = std::env::current_exe() {
        std::thread::spawn(move || {
            let ancien = ici.with_extension(ANCIEN);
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
        assert_eq!(lire(&v("v1.0.10", FICHIER, &bon), "1.0.9").unwrap().version, "1.0.10");
        for (tag, nom, d, ici) in [("v1.0.9", FICHIER, &bon[..], "1.0.9"), ("v1.0.8", FICHIER, &bon, "1.0.9"), ("v2.0.0", "other.exe", &bon, "1.0.9"), ("v2.0.0", FICHIER, "", "1.0.9"), ("v2.0.0/../x", FICHIER, &bon, "1.0.9"), ("launcher", FICHIER, &bon, "1.0.9")] {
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
        assert!(remplacer(&ici, &o).is_err(), "a kit without its launcher is refused");
        assert_eq!((std::fs::read(&ici).unwrap(), std::fs::read_dir(&d).unwrap().count()), (b"old".to_vec(), 1));
        fabrique::ajouter_suite(&mut o, &[b"MZ launcher"]);
        remplacer(&ici, &o).unwrap();
        assert_eq!((std::fs::read(&ici).unwrap(), std::fs::read(ici.with_extension(ANCIEN)).unwrap()), (o, b"old".to_vec()));
        std::fs::write(&ici, "not a program").unwrap();
        assert!(relancer(&ici).is_err());
        assert_eq!(std::fs::read(&ici).unwrap(), b"old", "the old kit is back");
        std::fs::remove_dir_all(d).unwrap();
    }
}
