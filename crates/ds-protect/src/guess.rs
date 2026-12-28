//! What a column probably says about a person. It is only an offer: a column that nobody confirmed never leaves.

use crate::shape::{self, Strength};
use ds_recipe::about::{Class, Identifier};
use ds_recipe::words::words;

/// What is known about a column before a person looks at it.
#[derive(Clone, Copy, Debug)]
pub struct Evidence<'a> {
    /// The name of the column.
    pub name: &'a str,
    /// What its type is.
    pub kind: Kind,
    /// Rows with a value.
    pub filled: u64,
    /// Different values.
    pub different: u64,
    /// Some of the different values.
    pub values: &'a [String],
    /// True when it is the key of its table or refers to another one.
    pub is_key: bool,
}

/// The types that matter for a guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Letters, also identifiers that only have digits.
    Text,
    /// Whole numbers.
    Integer,
    /// Other numbers.
    Decimal,
    /// Dates, with a time or without.
    Date,
    /// A time of the day, or yes and no.
    Small,
}

/// A guess with its reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guess {
    /// The class.
    pub class: Class,
    /// Which identifier it is, for a column that identifies.
    pub identifier: Option<Identifier>,
    /// Why.
    pub reason: Reason,
}

/// Why a class is a guess.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// This share of the values has the shape of the identifier, in percent.
    Shape {
        /// The share.
        percent: u8,
    },
    /// The name of the column says it.
    Name,
    /// It is a key, or refers to one.
    Key,
    /// It has the names of the files that the rows come from. They can say the month or the place that a copy hides.
    File,
    /// Nearly each value is another one.
    AllDifferent,
    /// Some texts have an email, a phone or a code inside.
    Inside,
    /// The texts are long.
    Long,
    /// It says when something happened.
    When,
    /// Each person has only one value. Only somebody who knows the person of each row can say this.
    OnePerPerson,
    /// Nothing shows that it is about a person.
    Nothing,
}

/// Of the values, the part that must have a shape so that the column has it.
const MOST: u8 = 60;
/// Letters of a text that somebody wrote, and not chose from a list.
const LONG: usize = 40;

/// The words of a name that say what it is, from the most exact to the least. All words of an entry must be there.
const NAMED: &[(&[&str], Class, Option<Identifier>)] = {
    use Class::{Describes, FreeText, Identifies, Sensitive};
    use Identifier::{
        Address, Card, Clabe, Company, Coordinates, Curp, Email, Iban, Ip, Name, Nss, Phone, Rfc,
    };
    &[
        (&["curp"], Identifies, Some(Curp)),
        (&["rfc"], Identifies, Some(Rfc)),
        (&["nss"], Identifies, Some(Nss)),
        (&["imss"], Identifies, Some(Nss)),
        (&["seguro", "social"], Identifies, Some(Nss)),
        (&["clabe"], Identifies, Some(Clabe)),
        (&["iban"], Identifies, Some(Iban)),
        (&["email"], Identifies, Some(Email)),
        (&["mail"], Identifies, Some(Email)),
        (&["correo"], Identifies, Some(Email)),
        (&["telefono"], Identifies, Some(Phone)),
        (&["celular"], Identifies, Some(Phone)),
        (&["movil"], Identifies, Some(Phone)),
        (&["whatsapp"], Identifies, Some(Phone)),
        (&["phone"], Identifies, Some(Phone)),
        (&["mobile"], Identifies, Some(Phone)),
        (&["tel"], Identifies, Some(Phone)),
        (&["ip"], Identifies, Some(Ip)),
        (&["tarjeta"], Identifies, Some(Card)),
        (&["card"], Identifies, Some(Card)),
        (&["latitud"], Identifies, Some(Coordinates)),
        (&["longitud"], Identifies, Some(Coordinates)),
        (&["latitude"], Identifies, Some(Coordinates)),
        (&["longitude"], Identifies, Some(Coordinates)),
        (&["coordenadas"], Identifies, Some(Coordinates)),
        (&["coordinates"], Identifies, Some(Coordinates)),
        // What describes comes before names, so that "fecha de nacimiento del paciente" is a date and not a name.
        (&["nacimiento"], Describes, None),
        (&["birth"], Describes, None),
        (&["birthday"], Describes, None),
        (&["birthdate"], Describes, None),
        (&["dob"], Describes, None),
        (&["edad"], Describes, None),
        (&["age"], Describes, None),
        (&["codigo", "postal"], Describes, None),
        (&["cp"], Describes, None),
        (&["c", "p"], Describes, None),
        (&["postal"], Describes, None),
        (&["postcode"], Describes, None),
        (&["zip"], Describes, None),
        (&["zipcode"], Describes, None),
        (&["diagnostico"], Sensitive, None),
        (&["diagnosis"], Sensitive, None),
        (&["enfermedad"], Sensitive, None),
        (&["disease"], Sensitive, None),
        (&["illness"], Sensitive, None),
        (&["padecimiento"], Sensitive, None),
        (&["alergia"], Sensitive, None),
        (&["alergias"], Sensitive, None),
        (&["allergy"], Sensitive, None),
        (&["allergies"], Sensitive, None),
        (&["medicamento"], Sensitive, None),
        (&["medication"], Sensitive, None),
        (&["tratamiento"], Sensitive, None),
        (&["treatment"], Sensitive, None),
        (&["discapacidad"], Sensitive, None),
        (&["disability"], Sensitive, None),
        (&["embarazo"], Sensitive, None),
        (&["pregnancy"], Sensitive, None),
        (&["sangre"], Sensitive, None),
        (&["blood"], Sensitive, None),
        (&["religion"], Sensitive, None),
        (&["etnia"], Sensitive, None),
        (&["ethnicity"], Sensitive, None),
        (&["race"], Sensitive, None),
        (&["indigena"], Sensitive, None),
        (&["sindicato"], Sensitive, None),
        (&["union", "member"], Sensitive, None),
        (&["partido"], Sensitive, None),
        (&["political"], Sensitive, None),
        (&["orientacion", "sexual"], Sensitive, None),
        (&["sexual", "orientation"], Sensitive, None),
        (&["salario"], Sensitive, None),
        (&["sueldo"], Sensitive, None),
        (&["nomina"], Sensitive, None),
        (&["salary"], Sensitive, None),
        (&["wage"], Sensitive, None),
        (&["income"], Sensitive, None),
        (&["ingresos"], Sensitive, None),
        (&["sexo"], Describes, None),
        (&["genero"], Describes, None),
        (&["sex"], Describes, None),
        (&["gender"], Describes, None),
        (&["estado", "civil"], Describes, None),
        (&["marital"], Describes, None),
        (&["nacionalidad"], Describes, None),
        (&["nationality"], Describes, None),
        (&["escolaridad"], Describes, None),
        (&["education"], Describes, None),
        (&["ocupacion"], Describes, None),
        (&["occupation"], Describes, None),
        (&["puesto"], Describes, None),
        (&["job"], Describes, None),
        (&["ciudad"], Describes, None),
        (&["city"], Describes, None),
        (&["municipio"], Describes, None),
        (&["alcaldia"], Describes, None),
        (&["estado"], Describes, None),
        (&["state"], Describes, None),
        (&["colonia"], Describes, None),
        (&["neighborhood"], Describes, None),
        (&["pais"], Describes, None),
        (&["country"], Describes, None),
        (&["direccion"], Identifies, Some(Address)),
        (&["domicilio"], Identifies, Some(Address)),
        (&["calle"], Identifies, Some(Address)),
        (&["address"], Identifies, Some(Address)),
        (&["street"], Identifies, Some(Address)),
        (&["razon", "social"], Identifies, Some(Company)),
        (&["empresa"], Identifies, Some(Company)),
        (&["company"], Identifies, Some(Company)),
        (&["employer"], Identifies, Some(Company)),
        (&["observaciones"], FreeText, None),
        (&["comentario"], FreeText, None),
        (&["comentarios"], FreeText, None),
        (&["notas"], FreeText, None),
        (&["notes"], FreeText, None),
        (&["note"], FreeText, None),
        (&["comment"], FreeText, None),
        (&["comments"], FreeText, None),
        (&["remarks"], FreeText, None),
        (&["apellido"], Identifies, Some(Name)),
        (&["apellidos"], Identifies, Some(Name)),
        (&["surname"], Identifies, Some(Name)),
        (&["lastname"], Identifies, Some(Name)),
        (&["firstname"], Identifies, Some(Name)),
        (&["fullname"], Identifies, Some(Name)),
        (&["last", "name"], Identifies, Some(Name)),
        (&["first", "name"], Identifies, Some(Name)),
        (&["full", "name"], Identifies, Some(Name)),
    ]
};

/// Words for a person. A column with one of them has the name of the person, or a number for them.
const PEOPLE: &[&str] = &[
    "paciente",
    "patient",
    "cliente",
    "customer",
    "client",
    "empleado",
    "employee",
    "alumno",
    "student",
    "pupil",
    "persona",
    "person",
    "titular",
    "holder",
    "beneficiario",
    "beneficiary",
    "vendedor",
    "seller",
    "medico",
    "doctor",
    "tutor",
    "contacto",
    "contact",
    "socio",
    "member",
    "usuario",
    "user",
    "afiliado",
    "asegurado",
    "responsable",
    "solicitante",
    "applicant",
    "huesped",
    "guest",
    "propietario",
    "owner",
    "trabajador",
    "worker",
];

/// Words for the name of a person or of a thing.
const NAME: &[&str] = &["nombre", "nombres", "name"];

/// The most probable class of a column.
#[must_use]
pub fn guess(evidence: &Evidence<'_>) -> Guess {
    by_shape(evidence)
        .or_else(|| by_name(evidence))
        .or_else(|| by_key(evidence))
        .or_else(|| by_text(evidence))
        .unwrap_or_else(|| by_use(evidence))
}

const fn found(class: Class, identifier: Option<Identifier>, reason: Reason) -> Guess {
    Guess {
        class,
        identifier,
        reason,
    }
}

fn by_shape(evidence: &Evidence<'_>) -> Option<Guess> {
    if !matches!(evidence.kind, Kind::Text | Kind::Integer) {
        return None;
    }
    let shapes: Vec<_> = evidence
        .values
        .iter()
        .filter_map(|value| shape::shape(value))
        .collect();
    let (first, strength) = *shapes
        .iter()
        .max_by_key(|(kind, _)| count(&shapes, *kind))?;
    let percent = percent(count(&shapes, first), evidence.values.len());
    let says = named(evidence.name).and_then(|(_, identifier)| identifier) == Some(first);
    let is_enough = strength == Strength::Strong || says;
    (percent >= MOST && is_enough).then_some(found(
        Class::Identifies,
        Some(first),
        Reason::Shape { percent },
    ))
}

fn count(shapes: &[(Identifier, Strength)], kind: Identifier) -> usize {
    shapes.iter().filter(|(other, _)| *other == kind).count()
}

fn percent(part: usize, all: usize) -> u8 {
    u8::try_from(part * 100 / all.max(1)).unwrap_or(100)
}

/// What the words of a name say.
fn named(name: &str) -> Option<(Class, Option<Identifier>)> {
    let words = words(name);
    let has = |all: &&[&str]| {
        all.iter()
            .all(|word| words.iter().any(|other| other == word))
    };
    NAMED
        .iter()
        .find(|(all, ..)| has(all))
        .map(|&(_, class, identifier)| (class, identifier))
}

fn by_name(evidence: &Evidence<'_>) -> Option<Guess> {
    if let Some((class, identifier)) = named(evidence.name) {
        return Some(found(class, identifier, Reason::Name));
    }
    let words = words(evidence.name);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    if !has(PEOPLE) && !(has(NAME) && words.len() == 1) {
        return None;
    }
    let is_worded = evidence
        .values
        .iter()
        .filter(|value| !value.contains(|letter: char| letter.is_ascii_digit()))
        .count();
    match evidence.kind {
        Kind::Text if percent(is_worded, evidence.values.len()) >= MOST => {
            // "Tipo de cliente" and "User status" have few values that many people share.
            let is_shared =
                evidence.different.saturating_mul(10) < evidence.filled && words.len() > 1;
            (!is_shared).then_some(found(
                Class::Identifies,
                Some(Identifier::Name),
                Reason::Name,
            ))
        }
        Kind::Text | Kind::Integer => Some(found(
            Class::Identifies,
            Some(Identifier::Code),
            Reason::Name,
        )),
        _ => None,
    }
}

fn by_key(evidence: &Evidence<'_>) -> Option<Guess> {
    evidence.is_key.then_some(found(
        Class::Identifies,
        Some(Identifier::Code),
        Reason::Key,
    ))
}

fn by_text(evidence: &Evidence<'_>) -> Option<Guess> {
    if evidence.kind != Kind::Text {
        return None;
    }
    // A column of numbers is not a text with something inside: one number of ten has the check digit of a card by
    // chance.
    let numbers = evidence.values.iter().filter(|value| is_number(value));
    let is_written = percent(numbers.count(), evidence.values.len()) < MOST;
    if is_written && evidence.values.iter().any(|value| shape::has_inside(value)) {
        return Some(found(Class::FreeText, None, Reason::Inside));
    }
    let long = evidence
        .values
        .iter()
        .filter(|value| value.chars().count() >= LONG);
    if percent(long.count(), evidence.values.len()) >= 20 {
        return Some(found(Class::FreeText, None, Reason::Long));
    }
    // One value for each row can find the row again in another file.
    let is_all =
        evidence.filled >= 20 && evidence.different.saturating_mul(10) >= evidence.filled * 9;
    if !is_all {
        return None;
    }
    let spaced = evidence
        .values
        .iter()
        .filter(|value| value.trim().contains(' '));
    Some(if percent(spaced.count(), evidence.values.len()) >= MOST {
        found(Class::FreeText, None, Reason::AllDifferent)
    } else {
        found(
            Class::Identifies,
            Some(Identifier::Code),
            Reason::AllDifferent,
        )
    })
}

/// True for a value that only has digits, with spaces or hyphens between them.
fn is_number(value: &str) -> bool {
    let mut letters = value.trim().chars();
    let is_part = |letter: char| letter.is_ascii_digit() || matches!(letter, ' ' | '-');
    value.contains(|letter: char| letter.is_ascii_digit()) && letters.all(is_part)
}

fn by_use(evidence: &Evidence<'_>) -> Guess {
    match evidence.kind {
        Kind::Date => found(Class::Describes, None, Reason::When),
        _ => found(Class::Other, None, Reason::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, kind: Kind, values: &[&str]) -> Guess {
        let values: Vec<String> = values.iter().map(ToString::to_string).collect();
        let count = u64::try_from(values.len()).unwrap();
        guess(&Evidence {
            name,
            kind,
            filled: count * 2,
            different: count,
            values: &values,
            is_key: false,
        })
    }

    #[test]
    fn the_shape_of_the_values_is_stronger_than_the_name() {
        let guess = of(
            "Notes 2",
            Kind::Text,
            &["ana@example.org", "luis@example.org", "none"],
        );
        assert_eq!(
            (guess.class, guess.identifier, guess.reason),
            (
                Class::Identifies,
                Some(Identifier::Email),
                Reason::Shape { percent: 66 }
            )
        );
    }

    #[test]
    fn a_number_is_a_phone_when_its_name_says_it() {
        let numbers = ["5512345678", "3312345678"];
        let phone = of("Teléfono", Kind::Text, &numbers);
        assert_eq!(phone.identifier, Some(Identifier::Phone));
        let other = of("Barcode", Kind::Text, &numbers);
        assert_ne!(other.identifier, Some(Identifier::Phone));
    }

    #[test]
    fn names_say_what_a_column_is_in_two_languages() {
        for (name, kind, values, class) in [
            (
                "Fecha de nacimiento del paciente",
                Kind::Date,
                ["1990-01-02", "1991-02-03"],
                Class::Describes,
            ),
            ("C.P.", Kind::Text, ["44100", "06700"], Class::Describes),
            (
                "Diagnóstico",
                Kind::Text,
                ["Asma", "Gripe"],
                Class::Sensitive,
            ),
            (
                "Monthly salary",
                Kind::Decimal,
                ["100.5", "200"],
                Class::Sensitive,
            ),
            (
                "Paciente",
                Kind::Text,
                ["Ana Ruiz", "Luis Gil"],
                Class::Identifies,
            ),
            ("Employee", Kind::Integer, ["1", "2"], Class::Identifies),
            (
                "Observaciones",
                Kind::Text,
                ["bien", "mal"],
                Class::FreeText,
            ),
            ("screen", Kind::Text, ["home", "cart"], Class::Other),
            ("Spent", Kind::Decimal, ["10.5", "11"], Class::Other),
        ] {
            assert_eq!(of(name, kind, &values).class, class, "{name}");
        }
    }

    #[test]
    fn a_text_with_an_identifier_inside_is_free_text() {
        let guess = of("Detail", Kind::Text, &["ok", "call 5512345678", "ok 2"]);
        assert_eq!(
            (guess.class, guess.reason),
            (Class::FreeText, Reason::Inside)
        );
    }

    #[test]
    fn a_column_of_long_numbers_is_not_a_free_text() {
        // The second number has the check digit of a card by chance.
        let numbers = ["4000123412341235", "4000123412341234", "4000123412341236"];
        let guess = of("Number", Kind::Text, &numbers);
        assert_eq!((guess.class, guess.reason), (Class::Other, Reason::Nothing));
        let guess = of("Loyalty card", Kind::Text, &numbers);
        assert_eq!(
            (guess.class, guess.identifier),
            (Class::Identifies, Some(Identifier::Card))
        );
    }
}
