//! Puts the empty launcher inside the kit, with the icon and the Windows details:
//! assembler <kit.exe> <lanceur.exe> <result.exe>
use moteur::{fabrique::*, *};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [kit, lanceur, but] = &a[..] else { panic!("assembler <kit.exe> <lanceur.exe> <result.exe>") };
    let lire = |p: &str| std::fs::read(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let v: Vec<u16> = env!("CARGO_PKG_VERSION").split('.').map(|n| n.parse().unwrap()).collect();
    let mut o = habiller(&lire(kit), include_bytes!("../../marque/logo.png"), &[("ProductName", PRODUIT), ("FileDescription", PRODUIT), ("CompanyName", "LinkAtPlug")], [v[0], v[1], v[2], 0], &std::env::temp_dir()).unwrap();
    ajouter_suite(&mut o, &[&lire(lanceur)]);
    std::fs::write(but, &o).unwrap();
    println!("{but}: {:.1} MB", o.len() as f64 / 1e6);
}
