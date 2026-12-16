#[derive(Clone, Copy)]
pub enum Country {
    Us,
    Fr,
}
const US_PEOPLE: &[&str] = &[
    "Marisol Quentaro",
    "Dexter Hallowby",
    "Imogen Tarkwell",
    "Rufus Elmendane",
    "Odessa Brightwater",
    "Leland Farrowgate",
    "Nadia Oxenhollow",
    "Calvin Thistlemore",
];
const FR_PEOPLE: &[&str] = &[
    "Capucine Ardouval",
    "Théodore Malinvert",
    "Océane Brisemont",
    "Lucien Favrelac",
    "Maëlys Tournebride",
    "Gaspard Quenneville",
    "Solène Vauperche",
    "Anselme Rochebrume",
];
const US_BANKS: &[&str] = &[
    "Larkmoor Federal Bank",
    "Quillhaven Savings Bank",
    "Tessemer Credit Union",
    "Brindlecross Bank & Trust",
];
const FR_BANKS: &[&str] = &[
    "Banque Fontclair",
    "Crédit du Val-Hérisson",
    "Caisse Rivebelle",
    "Banque Ostrevent",
];
const US_MERCHANTS: &[&str] = &[
    "Pindlewick Grocers",
    "Brassfern Coffee Co.",
    "Okaloo Rideshare",
    "Thistledown Hardware",
    "Marrowgate Pharmacy #212",
    "Sundapple Market",
    "Kettlebrook Gas & Go",
    "Wrenfield Books",
];
const FR_MERCHANTS: &[&str] = &[
    "Boulangerie Tournepierre",
    "Épicerie Vauclos",
    "Pharmacie des Trois Saules",
    "Librairie Mirebrume",
    "Garage Pontcassé",
    "Café de l'Écluse Verte",
    "Fromagerie Montaubrac",
    "Marché Saint-Orphise",
];
pub fn people(c: Country) -> &'static [&'static str] {
    match c {
        Country::Us => US_PEOPLE,
        Country::Fr => FR_PEOPLE,
    }
}
pub fn banks(c: Country) -> &'static [&'static str] {
    match c {
        Country::Us => US_BANKS,
        Country::Fr => FR_BANKS,
    }
}
pub fn merchants(c: Country) -> &'static [&'static str] {
    match c {
        Country::Us => US_MERCHANTS,
        Country::Fr => FR_MERCHANTS,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn name_tables_have_the_stated_sizes_and_no_duplicates() {
        for c in [Country::Us, Country::Fr] {
            for (table, size) in [(people(c), 8), (banks(c), 4), (merchants(c), 8)] {
                assert_eq!(table.len(), size);
                let unique: std::collections::BTreeSet<_> = table.iter().collect();
                assert_eq!(unique.len(), size);
                assert!(table.iter().all(|n| !n.contains('\t') && !n.contains('\n')));
            }
        }
    }
}
