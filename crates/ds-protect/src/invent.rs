//! Invented values, chosen with the key from lists of our own. The same original always gets the same one.

use crate::key::{Key, Purpose, signs};
use crate::space::Space;
use ds_recipe::about::Identifier;
use ds_recipe::copies::Language;
use ds_recipe::words::plain;

/// Signs after a value that must be unique: 60 bits.
const UNIQUE: usize = 12;
/// How many times a value is chosen again when it is the original by accident.
const TRIES: usize = 8;

const FIRST_ES: &[&str] = &[
    "Abril", "Adela", "Adrián", "Agustín", "Aldo", "Alma", "Amalia", "Andrés", "Arturo", "Aurora",
    "Beatriz", "Benito", "Bruno", "Camila", "Carmen", "César", "Clara", "Daniela", "Darío",
    "Diego", "Edgar", "Elena", "Elisa", "Emilio", "Ernesto", "Esteban", "Fabián", "Fátima",
    "Félix", "Gloria", "Gonzalo", "Hilda", "Hugo", "Ignacio", "Inés", "Irene", "Iván", "Jacinto",
    "Jimena", "Joaquín", "Julia", "Laura", "Leonor", "Lorenzo", "Lucía", "Marcos", "Marisol",
    "Mateo", "Mercedes", "Nadia", "Nicolás", "Noemí", "Octavio", "Olga", "Pablo", "Paloma",
    "Ramiro", "Rebeca", "Rocío", "Samuel", "Silvia", "Tomás", "Valeria", "Víctor",
];
const FIRST_EN: &[&str] = &[
    "Abigail", "Adam", "Alice", "Amber", "Andrew", "Audrey", "Barbara", "Benjamin", "Blake",
    "Bridget", "Caleb", "Carol", "Charles", "Chloe", "Claire", "Colin", "Daisy", "Derek", "Diana",
    "Dylan", "Edith", "Edward", "Ellen", "Ethan", "Faith", "Felix", "Fiona", "Gavin", "George",
    "Grace", "Hannah", "Harold", "Hazel", "Henry", "Irene", "Isaac", "Ivy", "Jack", "Jane",
    "Jasper", "Joan", "Joel", "Judith", "Keith", "Laura", "Leo", "Lily", "Lucas", "Mabel",
    "Martin", "Megan", "Miles", "Nathan", "Nora", "Oliver", "Paige", "Peter", "Rachel", "Robert",
    "Rose", "Simon", "Sophie", "Thomas", "Violet",
];
const LAST_ES: &[&str] = &[
    "Acosta",
    "Aguirre",
    "Alarcón",
    "Arroyo",
    "Ávila",
    "Ayala",
    "Barrera",
    "Becerra",
    "Bravo",
    "Bustos",
    "Cabrera",
    "Camacho",
    "Campos",
    "Cano",
    "Cárdenas",
    "Carrillo",
    "Castro",
    "Cervantes",
    "Contreras",
    "Corona",
    "Cortés",
    "Delgado",
    "Duarte",
    "Escobar",
    "Espinosa",
    "Estrada",
    "Figueroa",
    "Fuentes",
    "Galindo",
    "Gallegos",
    "Guerra",
    "Herrera",
    "Ibarra",
    "Juárez",
    "Lara",
    "Leyva",
    "Luna",
    "Macías",
    "Medina",
    "Mejía",
    "Miranda",
    "Montes",
    "Mora",
    "Navarro",
    "Ochoa",
    "Orozco",
    "Pacheco",
    "Padilla",
    "Peña",
    "Ponce",
    "Quintero",
    "Ríos",
    "Robles",
    "Rosales",
    "Salazar",
    "Sandoval",
    "Serrano",
    "Solís",
    "Tapia",
    "Trejo",
    "Valdez",
    "Vega",
    "Villegas",
    "Zamora",
];
const LAST_EN: &[&str] = &[
    "Abbott", "Adams", "Barker", "Barnes", "Bennett", "Bishop", "Boyd", "Brooks", "Burton", "Carr",
    "Chapman", "Coleman", "Cooper", "Cox", "Dawson", "Dixon", "Doyle", "Elliott", "Ellis",
    "Fisher", "Fleming", "Foster", "Fox", "Gibson", "Graham", "Grant", "Greene", "Harper", "Hart",
    "Holmes", "Hudson", "Hunt", "Jenkins", "Jordan", "Kelley", "Knight", "Lambert", "Lawson",
    "Lowe", "Marsh", "Mason", "Mills", "Murray", "Newman", "Oliver", "Palmer", "Parsons",
    "Pearson", "Perkins", "Porter", "Reid", "Rhodes", "Riley", "Sharp", "Shaw", "Spencer", "Stone",
    "Tucker", "Walsh", "Warren", "Watts", "Webb", "Wells", "Wheeler",
];
const FIRM_ES: &[&str] = &[
    "Comercial",
    "Distribuidora",
    "Grupo",
    "Servicios",
    "Talleres",
    "Papelería",
    "Transportes",
    "Productos",
];
const FIRM_EN: &[&str] = &[
    "Supplies",
    "Trading",
    "Group",
    "Services",
    "Workshop",
    "Partners",
    "Transport",
    "Products",
];
const STREET_ES: &[&str] = &[
    "de los Cedros",
    "del Molino",
    "de la Fuente",
    "del Puente",
    "de las Flores",
    "del Lago",
    "de los Olivos",
    "del Mirador",
    "de la Loma",
    "del Arroyo",
    "de los Pinos",
    "de la Cantera",
    "del Huerto",
    "de las Rosas",
    "del Faro",
    "de la Colina",
];
const STREET_EN: &[&str] = &[
    "Cedar", "Mill", "Fountain", "Bridge", "Garden", "Lake", "Olive", "Hilltop", "Meadow", "Brook",
    "Pine", "Quarry", "Orchard", "Rose", "Lantern", "Willow",
];

/// True for the kinds that have invented values. Codes with check digits do not: a right one can be of somebody.
#[must_use]
pub const fn can_invent(kind: Identifier) -> bool {
    matches!(
        kind,
        Identifier::Name
            | Identifier::FirstName
            | Identifier::Surname
            | Identifier::Company
            | Identifier::Address
            | Identifier::Email
            | Identifier::Phone
    )
}

/// Numbers from one secret number, one after the other.
struct Choices([u8; 32], usize);

impl Choices {
    fn next(&mut self, most: usize) -> usize {
        let start = self.1;
        self.1 += 4;
        let bytes = self.0.iter().skip(start).take(4);
        let number = bytes.fold(0_usize, |all, &byte| (all << 8) | usize::from(byte));
        number % most.max(1)
    }

    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list.get(self.next(list.len())).copied().unwrap_or_default()
    }
}

/// The invented value for an original, or `None` for a kind that has none.
///
/// `is_unique` adds signs, so that two originals do not get the same value.
#[must_use]
pub fn invented(
    key: &Key,
    kind: Identifier,
    language: Language,
    is_unique: bool,
    original: &str,
) -> Option<String> {
    let space = Space::Kind(kind);
    let normal = space.normal(original);
    let before = plain(original);
    (0..TRIES)
        .filter_map(|time| {
            let number = key.number(
                Purpose::Invented,
                &[&space.name(), &normal, &time.to_string()],
            );
            value(kind, language, is_unique, number)
        })
        .find(|value| !before.contains(&plain(value)))
}

fn value(
    kind: Identifier,
    language: Language,
    is_unique: bool,
    number: [u8; 32],
) -> Option<String> {
    let is_spanish = language == Language::Es;
    let choose = |spanish, english| if is_spanish { spanish } else { english };
    let first = choose(FIRST_ES, FIRST_EN);
    let last = choose(LAST_ES, LAST_EN);
    // The signs come from the end of the number, and the choices from its start.
    let mut end = number;
    end.reverse();
    let unique = signs(&end, UNIQUE);
    let mut from = Choices(number, 0);
    let text = match kind {
        Identifier::Name if is_spanish => {
            format!("{} {} {}", from.of(first), from.of(last), from.of(last))
        }
        Identifier::Name => format!("{} {}", from.of(first), from.of(last)),
        Identifier::FirstName => from.of(first).to_owned(),
        Identifier::Surname if is_spanish => format!("{} {}", from.of(last), from.of(last)),
        Identifier::Surname => from.of(last).to_owned(),
        Identifier::Company if is_spanish => {
            format!("{} {}", from.of(FIRM_ES), from.of(last))
        }
        Identifier::Company => format!("{} {}", from.of(last), from.of(FIRM_EN)),
        Identifier::Address if is_spanish => {
            format!("Calle {} {}", from.of(STREET_ES), 1 + from.next(999))
        }
        Identifier::Address => {
            format!("{} {} Street", 1 + from.next(999), from.of(STREET_EN))
        }
        Identifier::Email => {
            let name = plain(from.of(first));
            return Some(format!("{name}.{}@example.com", unique.to_lowercase()));
        }
        // No phone starts with a zero.
        Identifier::Phone => return Some(format!("0{:09}", from.next(1_000_000_000))),
        _ => return None,
    };
    Some(if is_unique {
        format!("{text} {unique}")
    } else {
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn key(byte: u8) -> Key {
        Key::new(&[byte; 32]).unwrap()
    }

    fn make(kind: Identifier, is_unique: bool, original: &str) -> String {
        invented(&key(1), kind, Language::Es, is_unique, original).unwrap()
    }

    #[test]
    fn the_same_person_gets_the_same_name_and_another_key_gives_another_one() {
        let name = make(Identifier::Name, false, "JOSÉ Pérez");
        assert_eq!(name, make(Identifier::Name, false, "jose perez"));
        let other = invented(&key(2), Identifier::Name, Language::Es, false, "jose perez");
        assert_ne!(Some(name), other);
    }

    #[test]
    fn unique_values_stay_unique() {
        for kind in [
            Identifier::Name,
            Identifier::Company,
            Identifier::Address,
            Identifier::Email,
        ] {
            let all: BTreeSet<String> = (0..5_000)
                .map(|number| make(kind, true, &format!("somebody {number}")))
                .collect();
            assert_eq!(all.len(), 5_000);
        }
    }

    #[test]
    fn an_email_and_a_phone_can_not_reach_anybody() {
        let email = make(Identifier::Email, false, "ana@company.mx");
        assert!(email.ends_with("@example.com") && email.is_ascii());
        let phone = make(Identifier::Phone, false, "55 1234 5678");
        assert!(phone.starts_with('0') && phone.len() == 10);
    }

    #[test]
    fn an_invented_value_is_never_the_original() {
        for first in FIRST_ES {
            assert_ne!(
                plain(&make(Identifier::FirstName, false, first)),
                plain(first)
            );
        }
    }

    #[test]
    fn a_code_with_check_digits_is_not_invented() {
        assert_eq!(
            invented(
                &key(1),
                Identifier::Curp,
                Language::Es,
                true,
                "HEGG560427MVZRRL04"
            ),
            None
        );
        assert!(!can_invent(Identifier::Curp));
    }

    #[test]
    fn the_lists_have_no_value_two_times() {
        for list in [FIRST_ES, FIRST_EN, LAST_ES, LAST_EN, STREET_ES, STREET_EN] {
            let all: BTreeSet<_> = list.iter().collect();
            assert_eq!(all.len(), list.len());
        }
    }
}
