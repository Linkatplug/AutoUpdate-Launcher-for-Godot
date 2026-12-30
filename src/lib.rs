//! Engine shared by the kit and the launcher: blocks, signed manifest, invitation code.
//! GitHub only provides signed data: never a command, a free path or a program to run.

pub mod exporter;
pub mod fabrique;
pub mod github;
pub mod installation;
pub mod maj;
pub mod projet;
pub mod publication;
#[cfg(debug_assertions)]
pub mod robot;
pub mod visuel;

use ring::{aead, digest, pbkdf2, signature};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

pub const PRODUIT: &str = "AutoUpdate Launcher for Godot";
pub const STUDIO: &str = "LNK Labs";
pub const SIGNATURE: &str = "By LNK Labs ©";
pub const SIGNATURE_LANCEUR: &str = "Launcher By LNK Labs ©";
pub const FORMAT: u32 = 1;
/// Manifest and signature in one file: half a publication is never read.
pub const FICHIER_VERSION: &str = "version.json";
const TAILLE_MAX_FICHIER: u64 = 8 << 30;
const TAILLE_MAX_BLOC: u32 = 4 << 20;
/// Bilingual message: dit!("français {x}", "english {x}", args...)
#[macro_export]
macro_rules! dit {
    ($fr:literal, $en:literal $(, $a:expr)* $(,)?) => { if $crate::anglais() { format!($en $(, $a)*) } else { format!($fr $(, $a)*) } };
}

static FRANCAIS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// English unless the user picks French.
pub fn anglais() -> bool {
    !FRANCAIS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn choisir_langue(francais: bool) {
    FRANCAIS.store(francais, std::sync::atomic::Ordering::Relaxed);
}

pub const ABIME: &str = "bloc abîmé";

pub type Res<T> = Result<T, String>;

pub fn signature_fausse() -> String {
    dit!("La signature de la version est fausse. Rien n'a été installé.", "The version signature is wrong. Nothing was installed.")
}

pub fn dire<E: std::fmt::Display>(quoi: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{quoi} : {e}")
}

/// Setting for tests only, ignored by the final build.
pub fn reglage_essai(nom: &str) -> Option<String> {
    if cfg!(debug_assertions) { std::env::var(nom).ok() } else { None }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Manifeste {
    pub format: u32,
    /// Game identifier: the manifest of another game is refused.
    pub jeu: String,
    pub version: String,
    /// Grows with every publication, even when going back to an older version.
    pub numero: u64,
    pub notes: String,
    /// When it was published, in seconds; 0 for the kits before 1.0.8.
    #[serde(default)]
    pub date: u64,
    /// Proof that the invitation code is right; empty when the game is open to everyone.
    pub temoin: String,
    /// Blocks already online stay in the publication that brought them.
    pub paquets: Vec<Paquet>,
    pub fichiers: Vec<Fichier>,
    pub lanceur: Option<Lanceur>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Paquet {
    pub etiquette: String,
    pub nom: String,
    pub taille: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Lanceur {
    pub numero: u64,
    pub fichier: Fichier,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Fichier {
    pub chemin: String,
    pub taille: u64,
    pub sha256: String,
    pub blocs: Vec<Bloc>,
}

/// Fingerprint and plain size, then package, position and size in that package.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Bloc {
    pub h: String,
    pub t: u32,
    pub p: u32,
    pub o: u64,
    pub c: u32,
}

#[derive(Serialize, Deserialize)]
struct Enveloppe {
    manifeste: String,
    signature: String,
}

// ---------------------------------------------------------------- tools
pub fn hexa(o: &[u8]) -> String {
    o.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn dehexa(t: &str) -> Res<Vec<u8>> {
    if t.len() % 2 != 0 || !t.is_ascii() {
        return Err("texte hexadécimal invalide".into());
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).map_err(|_| "texte hexadécimal invalide".into())).collect()
}

pub fn base64(o: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut t = String::with_capacity(o.len() * 4 / 3 + 4);
    for c in o.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            t.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    t
}

pub fn debase64(t: &str) -> Vec<u8> {
    let (mut o, mut n, mut bits) = (vec![], 0u32, 0);
    for c in t.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        (n, bits) = (n << 6 | v as u32, bits + 6);
        if bits >= 8 {
            bits -= 8;
            o.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    o
}

pub fn hasard<const N: usize>() -> [u8; N] {
    let mut o = [0u8; N];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut o).expect("no random source");
    o
}

pub fn sha256(o: &[u8]) -> String {
    hexa(digest::digest(&digest::SHA256, o).as_ref())
}

pub fn sha256_fichier(p: &std::path::Path) -> Res<String> {
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut c = digest::Context::new(&digest::SHA256);
    let mut tampon = vec![0; 1 << 20];
    loop {
        let n = f.read(&mut tampon).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(hexa(c.finish().as_ref()));
        }
        c.update(&tampon[..n]);
    }
}

/// A manifest path stays inside the version folder, without exception.
pub fn chemin_sur(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 180
        && c.split('/').all(|p| {
            let racine = p.split('.').next().unwrap_or("").to_ascii_uppercase();
            !p.is_empty()
                && !p.starts_with(['.', ' '])
                && !p.ends_with(['.', ' '])
                && p.chars().all(|c| c.is_ascii_alphanumeric() || " ._-()+~".contains(c))
                && !["CON", "PRN", "AUX", "NUL"].contains(&racine.as_str())
                && !(racine.len() == 4 && (racine.starts_with("COM") || racine.starts_with("LPT")))
        })
}

fn mot_sur(v: &str) -> bool {
    !v.is_empty() && v.len() <= 60 && v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) && !v.starts_with('.') && !v.contains("..")
}

pub fn version_sure(v: &str) -> bool {
    mot_sur(v) && v.len() <= 24
}

/// "Ma Super Île !" gives "ma-super-ile": folders, repository, program name.
pub fn simplifier(t: &str) -> String {
    let mut s = String::new();
    for c in t.to_lowercase().chars() {
        let c = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'û' | 'ù' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c => c,
        };
        match c {
            'œ' => s += "oe",
            'æ' => s += "ae",
            c if c.is_ascii_alphanumeric() => s.push(c),
            '\'' | '’' => {}
            _ if !s.ends_with('-') && !s.is_empty() => s.push('-'),
            _ => {}
        }
    }
    let s: String = s.chars().take(40).collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() || !chemin_sur(&s) { "jeu".into() } else { s }
}

pub fn maintenant() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Version and publication date on the clock of this PC: "0.1.8 du 30/12/2026 à 08h01".
/// Only the version when the date is unknown.
pub fn version_datee(version: &str, date: u64) -> String {
    let Some(d) = heure_locale(date).filter(|_| date > 0) else { return version.into() };
    if anglais() {
        let mois = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][(d.wMonth as usize).clamp(1, 12) - 1];
        format!("{version} ({} {mois} {}, {:02}:{:02})", d.wDay, d.wYear, d.wHour, d.wMinute)
    } else {
        format!("{version} du {:02}/{:02}/{} à {:02}h{:02}", d.wDay, d.wMonth, d.wYear, d.wHour, d.wMinute)
    }
}

fn heure_locale(t: u64) -> Option<windows_sys::Win32::Foundation::SYSTEMTIME> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Time::*};
    let f = t.checked_add(11_644_473_600)?.checked_mul(10_000_000)?; // Windows counts from 1601
    let f = FILETIME { dwLowDateTime: f as u32, dwHighDateTime: (f >> 32) as u32 };
    unsafe {
        let (mut utc, mut ici) = (std::mem::zeroed(), std::mem::zeroed());
        (FileTimeToSystemTime(&f, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut ici) != 0).then_some(ici)
    }
}

/// The line that announces an update, in the launcher and in the kit's preview.
pub fn version_dispo(version: &str, date: u64) -> String {
    let v = version_datee(version, date);
    // "0.1.8 du …" becomes "0.1.8 dispo du …"
    match v.strip_prefix(version) {
        Some(d) if !d.is_empty() => dit!("Version {version} dispo{d}", "Version {version} available{d}"),
        _ => dit!("Version {version} disponible", "Version {version} available"),
    }
}

impl Manifeste {
    pub fn signer(&self, cle: &signature::Ed25519KeyPair) -> Vec<u8> {
        let manifeste = serde_json::to_string(self).unwrap();
        let signature = hexa(cle.sign(manifeste.as_bytes()).as_ref());
        serde_json::to_vec(&Enveloppe { manifeste, signature }).unwrap()
    }

    /// Reads a manifest only if its signature is right, then checks every field.
    pub fn ouvrir(octets: &[u8], cle_publique: &[u8], jeu: &str) -> Res<Self> {
        let e: Enveloppe = serde_json::from_slice(octets).map_err(|_| dit!("La description de la version est illisible.", "The version description is unreadable."))?;
        signature::UnparsedPublicKey::new(&signature::ED25519, cle_publique)
            .verify(e.manifeste.as_bytes(), &dehexa(&e.signature)?)
            .map_err(|_| signature_fausse())?;
        let m: Self = serde_json::from_str(&e.manifeste).map_err(|_| dit!("Cette version demande un launcher plus récent.", "This version needs a newer launcher."))?;
        m.controler(jeu)?;
        Ok(m)
    }

    pub fn controler(&self, jeu: &str) -> Res<()> {
        if self.format != FORMAT {
            return Err(dit!("Cette version demande un launcher plus récent.", "This version needs a newer launcher."));
        }
        if self.jeu != jeu || !version_sure(&self.version) || self.numero == 0 || self.numero >= 1_000_000 {
            return Err(dit!("Cette version n'est pas celle du jeu.", "This version does not belong to this game."));
        }
        if !self.paquets.iter().all(|p| mot_sur(&p.etiquette) && mot_sur(&p.nom)) {
            return Err(dit!("Description incohérente des paquets.", "Inconsistent package description."));
        }
        for l in [&self.fichiers[..], self.lanceur.as_ref().map_or(&[][..], |l| std::slice::from_ref(&l.fichier))] {
            let mut vus = std::collections::HashSet::new();
            for f in l {
                if !chemin_sur(&f.chemin) {
                    return Err(dit!("Chemin refusé : {}", "Refused path: {}", f.chemin));
                }
                let total: u64 = f.blocs.iter().map(|b| b.t as u64).sum();
                let bornes = f.blocs.iter().all(|b| {
                    let place = self.paquets.get(b.p as usize).map_or(0, |p| p.taille);
                    b.t > 0 && b.t <= TAILLE_MAX_BLOC && b.c > 0 && b.c <= TAILLE_MAX_BLOC + 65_536 && b.h.len() == 64 && b.o.checked_add(b.c as u64).is_some_and(|x| x <= place)
                });
                if !vus.insert(f.chemin.to_ascii_lowercase()) || total != f.taille || f.taille > TAILLE_MAX_FICHIER || !bornes {
                    return Err(dit!("Description incohérente du fichier {}", "Inconsistent description of {}", f.chemin));
                }
            }
        }
        Ok(())
    }

    pub fn dossier(&self) -> String {
        format!("{:06}-{}", self.numero, self.version)
    }

    pub fn taille(&self) -> u64 {
        self.fichiers.iter().map(|f| f.taille).sum()
    }

    /// Download size of a first install.
    pub fn poids(&self) -> u64 {
        let mut vus = std::collections::HashSet::new();
        self.fichiers.iter().flat_map(|f| &f.blocs).filter(|b| vus.insert(&b.h)).map(|b| b.c as u64).sum()
    }
}

/// Tag of this publication on GitHub.
pub fn etiquette(numero: u64) -> String {
    format!("n{numero}")
}

// ---------------------------------------------------------------- invitation code
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// 20 characters, 100 random bits: AAAAA-AAAAA-AAAAA-AAAAA
pub fn nouveau_code() -> String {
    let t: Vec<char> = hasard::<20>().iter().map(|b| ALPHABET[(b % 32) as usize] as char).collect();
    t.chunks(5).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

/// Finds the code inside a whole copied message: XXXXX-XXXXX-XXXXX-XXXXX.
pub fn code_dans(t: &str) -> Option<String> {
    let mots = t.split(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    mots.map(|m| m.trim_matches('-')).find(|m| m.split('-').count() == 4 && m.split('-').all(|g| g.len() == 5)).map(str::to_uppercase)
}

#[derive(Clone, PartialEq)]
pub struct Cle([u8; 32]);

impl Cle {
    pub fn depuis(code: &str, jeu: &str) -> Res<Self> {
        let t: String = code.to_uppercase().chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        }).collect();
        if t.len() != 20 {
            return Err(dit!("Le code compte vingt lettres et chiffres.", "The code has twenty letters and digits."));
        }
        let mut k = [0; 32];
        pbkdf2::derive(pbkdf2::PBKDF2_HMAC_SHA256, 100_000.try_into().unwrap(), format!("autoupdate-launcher/1/{jeu}").as_bytes(), t.as_bytes(), &mut k);
        Ok(Self(k))
    }

    pub fn temoin(&self) -> String {
        let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.0);
        hexa(&ring::hmac::sign(&k, b"temoin").as_ref()[..16])
    }

    fn aead(&self) -> aead::LessSafeKey {
        aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &self.0).unwrap())
    }
}

/// The nonce comes from the content's fingerprint: it only repeats for identical content.
fn nonce(empreinte: &str) -> Res<aead::Nonce> {
    aead::Nonce::try_assume_unique_for_key(&dehexa(empreinte.get(..24).ok_or("nonce")?)?).map_err(|_| "nonce".into())
}

pub fn emballer(clair: &[u8], cle: Option<&Cle>) -> Res<Vec<u8>> {
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(clair).map_err(|e| e.to_string())?;
    let mut o = z.finish().map_err(|e| e.to_string())?;
    if let Some(k) = cle {
        k.aead().seal_in_place_append_tag(nonce(&sha256(clair))?, aead::Aad::empty(), &mut o).map_err(|_| "chiffrement".to_string())?;
    }
    Ok(o)
}

pub fn deballer(b: &Bloc, mut o: Vec<u8>, cle: Option<&Cle>) -> Res<Vec<u8>> {
    if let Some(k) = cle {
        let n = k.aead().open_in_place(nonce(&b.h)?, aead::Aad::empty(), &mut o).map_err(|_| ABIME.to_string())?.len();
        o.truncate(n);
    }
    let mut clair = Vec::with_capacity(b.t as usize);
    flate2::read::DeflateDecoder::new(&o[..]).take(b.t as u64 + 1).read_to_end(&mut clair).map_err(|_| ABIME.to_string())?;
    if clair.len() != b.t as usize || sha256(&clair) != b.h {
        return Err(ABIME.into());
    }
    Ok(clair)
}

/// Cuts by content: inserting a few bytes does not move every following cut.
pub fn decouper(o: &[u8]) -> Vec<&[u8]> {
    const MINI: usize = 64 << 10;
    const MAXI: usize = 1 << 20;
    const MASQUE: u64 = ((1 << 18) - 1) << 40; // blocks of about 256 KiB
    let mut table = [0u64; 256];
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    for t in table.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *t = x;
    }
    let (mut l, mut debut) = (Vec::new(), 0);
    while debut < o.len() {
        let fin = (debut + MAXI).min(o.len());
        let (mut i, mut h) = ((debut + MINI).min(fin), 0u64);
        while i < fin {
            h = (h << 1).wrapping_add(table[o[i] as usize]);
            i += 1;
            if h & MASQUE == 0 {
                break;
            }
        }
        l.push(&o[debut..i]);
        debut = i;
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_of_a_version() {
        // noon in the middle of a month: same month and year in every time zone
        let t = version_datee("0.1.8", 1_797_422_400);
        assert!(t.starts_with("0.1.8 (") && t.contains(" Dec 2026, "), "{t}");
        assert!(version_dispo("0.1.8", 1_797_422_400).starts_with("Version 0.1.8 available ("));
        assert_eq!(version_datee("0.1.8", 0), "0.1.8");
        assert_eq!(version_dispo("0.1.8", 0), "Version 0.1.8 available");
        assert_eq!(version_datee("0.1.8", u64::MAX), "0.1.8");
        // published by a kit before 1.0.8
        let m: Manifeste = serde_json::from_str(r#"{"format":1,"jeu":"a","version":"0.1.5","numero":5,"notes":"","temoin":"","paquets":[],"fichiers":[],"lanceur":null}"#).unwrap();
        assert_eq!(m.date, 0);
    }
}
