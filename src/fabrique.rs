//! Makes a player launcher from the empty one: icon and name in the Windows resources,
//! then the game's settings and pictures at the end of the file. No compiler needed.
use crate::*;
use std::io::{Seek, SeekFrom};
use std::path::Path;

const TAILLES: [u32; 6] = [256, 64, 48, 32, 24, 16];
// never change it: the launchers and kits already out there look for these sixteen bytes
const MARQUE: &[u8; 16] = b"AULfG-LinkAtPlug";

/// What a launcher knows about its game. No GitHub key and no invitation code in here.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Fiche {
    pub jeu: String,
    pub nom: String,
    pub programme: String,
    pub adresse: String,
    pub cle_publique: String,
    /// The game is locked with an invitation code.
    pub verrou: bool,
    pub couleur: [u8; 3],
    pub titre_visible: bool,
    /// Language shown first; the player can change it.
    pub francais: bool,
    pub numero: u64,
    /// First version of this game in a repository that held those of another one.
    #[serde(default)]
    pub depuis: u64,
}

#[derive(Clone, Default)]
pub struct Contenu {
    pub fiche: Fiche,
    pub fond: Vec<u8>,
    pub icone: Vec<u8>,
}

/// Appends blobs to a program; `lire_suite` finds them again.
pub fn ajouter_suite(exe: &mut Vec<u8>, blobs: &[&[u8]]) {
    let debut = exe.len();
    for b in blobs {
        exe.extend((b.len() as u64).to_le_bytes());
        exe.extend(*b);
    }
    let t = (exe.len() - debut) as u64;
    exe.extend(t.to_le_bytes());
    exe.extend(MARQUE);
}

pub fn lire_suite(exe: &Path) -> Option<Vec<Vec<u8>>> {
    let mut f = std::fs::File::open(exe).ok()?;
    let taille = f.metadata().ok()?.len();
    let mut q = [0u8; 24];
    f.seek(SeekFrom::Start(taille.checked_sub(24)?)).ok()?;
    f.read_exact(&mut q).ok()?;
    let n = u64::from_le_bytes(q[..8].try_into().unwrap());
    if &q[8..] != MARQUE || n > taille - 24 {
        return None;
    }
    let mut o = vec![0; n as usize];
    f.seek(SeekFrom::Start(taille - 24 - n)).ok()?;
    f.read_exact(&mut o).ok()?;
    let (mut l, mut i) = (vec![], 0usize);
    while i < o.len() {
        let t = u64::from_le_bytes(o.get(i..i + 8)?.try_into().unwrap()) as usize;
        l.push(o.get(i + 8..(i + 8).checked_add(t)?)?.to_vec());
        i += 8 + t;
    }
    Some(l)
}

impl Contenu {
    pub fn lire(exe: &Path) -> Option<Self> {
        let l = lire_suite(exe)?;
        let [f, fond, icone] = <[Vec<u8>; 3]>::try_from(l).ok()?;
        Some(Self { fiche: serde_json::from_slice(&f).ok()?, fond, icone })
    }
}

/// Builds the launcher in memory. Same input, same bytes: an unchanged launcher is never sent again.
pub fn fabriquer(vide: &[u8], c: &Contenu, travail: &Path) -> Res<Vec<u8>> {
    let mut o = habiller(vide, &c.icone, None, &[("ProductName", &c.fiche.nom), ("FileDescription", &c.fiche.nom), ("CompanyName", STUDIO), ("InternalName", &c.fiche.programme)], [1, 0, c.fiche.numero.min(65535) as u16, 0], travail)?;
    ajouter_suite(&mut o, &[&serde_json::to_vec(&c.fiche).unwrap(), &c.fond, &c.icone]);
    Ok(o)
}

/// Puts an icon and the "Details" tab texts into a program. `petite`: simpler drawing for the sizes up to 32 px.
pub fn habiller(exe: &[u8], icone: &[u8], petite: Option<&[u8]>, textes: &[(&str, &str)], version: [u16; 4], travail: &Path) -> Res<Vec<u8>> {
    use windows_sys::Win32::System::LibraryLoader::*;
    std::fs::create_dir_all(travail).map_err(|e| e.to_string())?;
    let p = travail.join(format!("fabrique-{}.exe", hexa(&hasard::<6>())));
    std::fs::write(&p, exe).map_err(dire("fabrique"))?;
    let lire = |o: &[u8]| image::load_from_memory(o).map_err(|_| dit!("Cette icône est illisible.", "This icon cannot be read."));
    let (i, petite) = (lire(icone)?, petite.map(lire).transpose()?);
    let images: Vec<Vec<u8>> = TAILLES.iter().map(|t| image_icone(petite.as_ref().filter(|_| *t <= 32).unwrap_or(&i), *t)).collect();
    let mut groupe = [0u16, 1, TAILLES.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
    for (n, (t, o)) in TAILLES.iter().zip(&images).enumerate() {
        groupe.extend([*t as u8, *t as u8, 0, 0, 1, 0, 32, 0]);
        groupe.extend((o.len() as u32).to_le_bytes());
        groupe.extend((n as u16 + 1).to_le_bytes());
    }
    let details = bloc_version(textes, version);
    let large: Vec<u16> = p.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut bon = false;
    // antivirus software may hold the new file for a moment
    for essai in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(150 * essai));
        bon = unsafe {
            let h = BeginUpdateResourceW(large.as_ptr(), 0);
            if h.is_null() {
                continue;
            }
            let poser = |genre: u16, nom: u16, o: &[u8]| UpdateResourceW(h, genre as usize as *const u16, nom as usize as *const u16, 0x0409, o.as_ptr() as *const _, o.len() as u32) != 0;
            let tout = images.iter().enumerate().all(|(n, o)| poser(3, n as u16 + 1, o)) && poser(14, 1, &groupe) && poser(16, 1, &details);
            EndUpdateResourceW(h, !tout as i32) != 0 && tout
        };
        if bon {
            break;
        }
    }
    let r = std::fs::read(&p);
    let _ = std::fs::remove_file(&p);
    if !bon {
        return Err(dit!("Windows a empêché de fabriquer le launcher. Un antivirus le bloque peut-être.", "Windows prevented building the launcher. An antivirus may be blocking it."));
    }
    r.map_err(dire("fabrique"))
}

/// The same pictures as a .ico file, for the shortcuts.
pub fn fichier_ico(icone: &[u8]) -> Option<Vec<u8>> {
    let i = image::load_from_memory(icone).ok()?;
    let images = TAILLES.map(|t| image_icone(&i, t));
    let mut o: Vec<u8> = [0u16, 1, TAILLES.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect();
    let mut place = 6 + 16 * TAILLES.len();
    for (t, i) in TAILLES.iter().zip(&images) {
        o.extend([*t as u8, *t as u8, 0, 0, 1, 0, 32, 0]);
        o.extend((i.len() as u32).to_le_bytes());
        o.extend((place as u32).to_le_bytes());
        place += i.len();
    }
    o.extend(images.concat());
    Some(o)
}

/// 256 px as PNG, smaller ones as plain bitmaps: what Explorer reads everywhere.
fn image_icone(i: &image::DynamicImage, t: u32) -> Vec<u8> {
    let i = carree(i, t);
    if t == 256 {
        let mut o = std::io::Cursor::new(vec![]);
        let _ = i.write_to(&mut o, image::ImageFormat::Png);
        return o.into_inner();
    }
    let mut o = vec![];
    for n in [40, t, t * 2] {
        o.extend(n.to_le_bytes());
    }
    o.extend([1, 0, 32, 0]);
    o.extend([0u8; 24]);
    for y in (0..t).rev() {
        for x in 0..t {
            let p = i.get_pixel(x, y).0;
            o.extend([p[2], p[1], p[0], p[3]]);
        }
    }
    o.extend(vec![0u8; (t.div_ceil(32) * 4 * t) as usize]);
    o
}

/// Fits a picture in a transparent square.
pub fn carree(i: &image::DynamicImage, t: u32) -> image::RgbaImage {
    let r = i.resize(t, t, image::imageops::FilterType::Lanczos3).to_rgba8();
    let mut o = image::RgbaImage::new(t, t);
    image::imageops::overlay(&mut o, &r, ((t - r.width()) / 2) as i64, ((t - r.height()) / 2) as i64);
    o
}

/// VS_VERSIONINFO, the block behind the "Details" tab.
fn bloc_version(textes: &[(&str, &str)], v: [u16; 4]) -> Vec<u8> {
    fn noeud(cle: &str, valeur: &[u8], texte: bool, enfants: &[Vec<u8>]) -> Vec<u8> {
        let aligner = |o: &mut Vec<u8>| while o.len() % 4 != 0 { o.push(0) };
        let mut o = vec![0u8; 6];
        o.extend(cle.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        aligner(&mut o);
        o.extend(valeur);
        for e in enfants {
            aligner(&mut o);
            o.extend(e);
        }
        let (n, l) = (o.len() as u16, if texte { valeur.len() / 2 } else { valeur.len() } as u16);
        o[0..2].copy_from_slice(&n.to_le_bytes());
        o[2..4].copy_from_slice(&l.to_le_bytes());
        o[4..6].copy_from_slice(&(texte as u16).to_le_bytes());
        o
    }
    let (haut, bas) = ((v[0] as u32) << 16 | v[1] as u32, (v[2] as u32) << 16 | v[3] as u32);
    let fixe: Vec<u8> = [0xfeef_04bdu32, 0x1_0000, haut, bas, haut, bas, 0x3f, 0, 0x4_0004, 1, 0, 0, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
    let numero = v.map(|n| n.to_string()).join(".");
    let l: Vec<Vec<u8>> = textes.iter().copied().chain([("FileVersion", numero.as_str()), ("ProductVersion", numero.as_str())])
        .map(|(c, t)| noeud(c, &t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>(), true, &[])).collect();
    let chaines = noeud("StringFileInfo", &[], true, &[noeud("040904b0", &[], true, &l)]);
    let langues = noeud("VarFileInfo", &[], true, &[noeud("Translation", &[0x09, 0x04, 0xb0, 0x04], false, &[])]);
    noeud("VS_VERSION_INFO", &fixe, false, &[chaines, langues])
}

/// Background ready for the launcher: at most 1920 px wide, in JPEG.
pub fn preparer_fond(o: &[u8]) -> Res<Vec<u8>> {
    let mut l = image::ImageReader::new(std::io::Cursor::new(o)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limites = image::Limits::default();
    (limites.max_image_width, limites.max_image_height) = (Some(16000), Some(16000));
    l.limits(limites);
    let i = l.decode().map_err(|_| dit!("Cette image est illisible. Prends un PNG ou un JPG.", "This picture cannot be read. Use a PNG or a JPG."))?;
    let i = if i.width() > 1920 { i.resize(1920, 4000, image::imageops::FilterType::Lanczos3) } else { i };
    let mut s = std::io::Cursor::new(vec![]);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut s, 88).encode_image(&i.to_rgb8()).map_err(|e| e.to_string())?;
    Ok(s.into_inner())
}

/// Icon as PNG, 256 px at most.
pub fn preparer_icone(o: &[u8]) -> Res<Vec<u8>> {
    let i = image::load_from_memory(o).map_err(|_| dit!("Cette icône est illisible. Prends un PNG carré.", "This icon cannot be read. Use a square PNG."))?;
    let mut s = std::io::Cursor::new(vec![]);
    carree(&i, 256).write_to(&mut s, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(s.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn range_et_relit() {
        let d = std::env::temp_dir().join(format!("aul-fabrique-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbaImage::from_pixel(40, 20, image::Rgba([255, 90, 54, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let icone = preparer_icone(png.get_ref()).unwrap();
        let c = Contenu { fiche: Fiche { nom: "Île d'été".into(), programme: "ile.exe".into(), numero: 3, ..Default::default() }, fond: preparer_fond(png.get_ref()).unwrap(), icone };
        // any program will do: the test itself
        let vide = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let o = fabriquer(&vide, &c, &d).unwrap();
        assert!(o == fabriquer(&vide, &c, &d).unwrap(), "same input, same launcher");
        let p = d.join("ile.exe");
        std::fs::write(&p, &o).unwrap();
        let r = Contenu::lire(&p).unwrap();
        assert!(r.fiche == c.fiche && r.fond == c.fond && r.icone == c.icone);
        assert!(std::process::Command::new(&p).arg("--list").output().unwrap().status.success(), "still runs");
        assert!(Contenu::lire(&std::env::current_exe().unwrap()).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
}
