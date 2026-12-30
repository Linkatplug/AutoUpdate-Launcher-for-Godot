//! Puts the empty launcher inside the kit, with the icon and the Windows details:
//! assembler <kit.exe> <lanceur.exe> <folder>
use moteur::{fabrique::*, *};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [kit, lanceur, dossier] = &a[..] else { panic!("assembler <kit.exe> <lanceur.exe> <folder>") };
    let lire = |p: &str| std::fs::read(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let v: Vec<u16> = env!("CARGO_PKG_VERSION").split('.').map(|n| n.parse().unwrap()).collect();
    let mut o = habiller(&lire(kit), include_bytes!("../../marque/logo.png"), Some(include_bytes!("../../marque/logo-petit.png")), &[("ProductName", PRODUIT), ("FileDescription", PRODUIT), ("CompanyName", STUDIO)], [v[0], v[1], v[2], 0], &std::env::temp_dir()).unwrap();
    ajouter_suite(&mut o, &[&lire(lanceur)]);
    let but = std::path::Path::new(dossier).join(maj::fichier(env!("CARGO_PKG_VERSION")));
    std::fs::write(&but, &o).unwrap();
    println!("{}: {:.1} MB", but.display(), o.len() as f64 / 1e6);
}
