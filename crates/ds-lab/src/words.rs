//! Invented people, places and things, and the identifiers of Mexico with their check digits.

use crate::random::Random;

/// First names in Spanish, with the gender letter of a CURP.
pub const NOMBRES: &[(&str, char)] = &[
    ("María", 'M'),
    ("José", 'H'),
    ("Guadalupe", 'M'),
    ("Juan", 'H'),
    ("Verónica", 'M'),
    ("Luis", 'H'),
    ("Ana", 'M'),
    ("Carlos", 'H'),
    ("Sofía", 'M'),
    ("Jesús", 'H'),
    ("Lucía", 'M'),
    ("Raúl", 'H'),
    ("Itzel", 'M'),
    ("Héctor", 'H'),
    ("Ximena", 'M'),
    ("Iván", 'H'),
    ("Beatriz", 'M'),
    ("Óscar", 'H'),
    ("Rocío", 'M'),
    ("Andrés", 'H'),
    ("Paola", 'M'),
    ("Efraín", 'H'),
    ("Inés", 'M'),
    ("Tomás", 'H'),
];

/// Family names in Spanish.
pub const APELLIDOS: &[&str] = &[
    "García",
    "Hernández",
    "Martínez",
    "López",
    "González",
    "Pérez",
    "Rodríguez",
    "Sánchez",
    "Ramírez",
    "Cruz",
    "Flores",
    "Gómez",
    "Morales",
    "Vázquez",
    "Jiménez",
    "Reyes",
    "Díaz",
    "Torres",
    "Gutiérrez",
    "Ruiz",
    "Mendoza",
    "Aguilar",
    "Ortiz",
    "Castillo",
    "Muñoz",
    "Núñez",
    "Peña",
    "Ibáñez",
    "Quiroz",
    "Zúñiga",
];

/// First names in English.
pub const FIRST_NAMES: &[&str] = &[
    "Alice", "Brian", "Clara", "Daniel", "Emma", "Frank", "Grace", "Henry", "Irene", "Jack",
    "Karen", "Liam", "Megan", "Noah", "Olivia", "Peter", "Quinn", "Rachel", "Simon", "Tara",
    "Victor", "Wendy",
];

/// Family names in English.
pub const LAST_NAMES: &[&str] = &[
    "Adams", "Baker", "Carter", "Dawson", "Ellis", "Foster", "Graham", "Hughes", "Irving",
    "Jenkins", "Keller", "Lawson", "Mason", "Nolan", "O'Brien", "Parker", "Quigley", "Reid",
    "Sutton", "Turner", "Walsh", "Young",
];

/// Cities of Mexico, with the code of the state in a CURP and a postal code.
pub const CIUDADES: &[(&str, &str, &str)] = &[
    ("Ciudad de México", "DF", "06700"),
    ("Monterrey", "NL", "64000"),
    ("Guadalajara", "JC", "44100"),
    ("Mérida", "YN", "97000"),
    ("Puebla", "PL", "72000"),
    ("Querétaro", "QT", "76000"),
    ("León", "GT", "37000"),
    ("Tijuana", "BC", "22000"),
    ("Oaxaca", "OC", "68000"),
    ("Morelia", "MN", "58000"),
    ("Cancún", "QR", "77500"),
    ("Xalapa", "VZ", "91000"),
];

/// Products in Spanish, with a price in cents.
pub const PRODUCTOS: &[(&str, i64)] = &[
    ("Café molido 500 g", 14_950),
    ("Azúcar 1 kg", 3_250),
    ("Aceite de oliva 750 ml", 21_900),
    ("Té de manzanilla", 4_590),
    ("Galletas de avena", 3_875),
    ("Miel de abeja 1 L", 18_000),
    ("Chocolate de mesa", 6_625),
    ("Harina de maíz 1 kg", 2_390),
    ("Arroz 1 kg", 3_480),
    ("Frijol negro 1 kg", 4_260),
    ("Sal de mar 500 g", 2_745),
    ("Vainilla 250 ml", 9_990),
];

/// Products in English, with a price in cents.
pub const PRODUCTS: &[(&str, i64)] = &[
    ("Desk lamp", 3_499),
    ("Office chair", 12_900),
    ("Notebook, ruled", 425),
    ("Stapler", 899),
    ("Monitor stand", 4_550),
    ("Paper A4, 500 sheets", 610),
    ("Whiteboard", 7_825),
    ("Marker set", 1_260),
    ("Filing cabinet", 18_999),
    ("Wall clock", 2_175),
    ("USB cable", 799),
    ("Coat rack", 5_340),
];

/// Months in Spanish.
pub const MESES: &[&str] = &[
    "Enero",
    "Febrero",
    "Marzo",
    "Abril",
    "Mayo",
    "Junio",
    "Julio",
    "Agosto",
    "Septiembre",
    "Octubre",
    "Noviembre",
    "Diciembre",
];

/// Months in English.
pub const MONTHS: &[&str] = &[
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Removes the accents of Spanish letters.
#[must_use]
pub fn plain(text: &str) -> String {
    text.chars()
        .map(|letter| match letter {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            'Á' => 'A',
            'É' => 'E',
            'Í' => 'I',
            'Ó' => 'O',
            'Ú' | 'Ü' => 'U',
            'Ñ' => 'N',
            other => other,
        })
        .collect()
}

/// An invented person of Mexico.
#[derive(Clone, Debug)]
pub struct Persona {
    /// First name.
    pub nombre: String,
    /// First family name.
    pub paterno: String,
    /// Second family name.
    pub materno: String,
    /// Day of birth.
    pub nacimiento: Day,
    /// Valid CURP, with its check digit.
    pub curp: String,
    /// Valid RFC of a person, with its check digit.
    pub rfc: String,
    /// Position in [`CIUDADES`].
    pub ciudad: usize,
    /// Ten digits.
    pub telefono: String,
    /// An address in a reserved domain.
    pub correo: String,
}

impl Persona {
    /// First name and both family names.
    #[must_use]
    pub fn completo(&self) -> String {
        format!("{} {} {}", self.nombre, self.paterno, self.materno)
    }
}

/// Invents a person. The number makes the email different from all others.
pub fn persona(random: &mut Random, number: usize) -> Persona {
    let (nombre, gender) = NOMBRES[random.index(NOMBRES.len())];
    let paterno = random.pick(APELLIDOS);
    let materno = random.pick(APELLIDOS);
    let nacimiento = Day::new(
        i32::try_from(random.between(1950, 2005)).unwrap_or(1980),
        u32::try_from(random.between(1, 12)).unwrap_or(1),
        u32::try_from(random.between(1, 28)).unwrap_or(1),
    );
    let ciudad = random.index(CIUDADES.len());
    let curp = curp(
        random,
        nombre,
        paterno,
        materno,
        nacimiento,
        gender,
        CIUDADES[ciudad].1,
    );
    let rfc = rfc(random, &curp);
    let correo = format!(
        "{}.{}{number}@example.com",
        plain(nombre).to_lowercase(),
        plain(paterno).to_lowercase()
    );
    Persona {
        nombre: nombre.into(),
        paterno: paterno.into(),
        materno: materno.into(),
        nacimiento,
        curp,
        rfc,
        ciudad,
        telefono: format!("55{:08}", random.between(10_000_000, 99_999_999)),
        correo,
    }
}

const CURP_LETTERS: &str = "0123456789ABCDEFGHIJKLMNÑOPQRSTUVWXYZ";

/// Calculates the last digit of a CURP from its first 17 characters.
#[must_use]
pub fn curp_check_digit(first: &str) -> char {
    let sum: usize = first
        .chars()
        .enumerate()
        .map(|(position, letter)| {
            CURP_LETTERS
                .chars()
                .position(|known| known == letter)
                .unwrap_or(0)
                * (18 - position)
        })
        .sum();
    char::from_digit(u32::try_from((10 - sum % 10) % 10).unwrap_or(0), 10).unwrap_or('0')
}

fn curp(
    random: &mut Random,
    nombre: &str,
    paterno: &str,
    materno: &str,
    day: Day,
    gender: char,
    state: &str,
) -> String {
    let upper = |text: &str| plain(text).to_uppercase();
    let (nombre, paterno, materno) = (upper(nombre), upper(paterno), upper(materno));
    let vowel = |text: &str| {
        text.chars()
            .skip(1)
            .find(|letter| "AEIOU".contains(*letter))
            .unwrap_or('X')
    };
    let consonant = |text: &str| {
        text.chars()
            .skip(1)
            .find(|letter| !"AEIOU".contains(*letter))
            .unwrap_or('X')
    };
    let first = |text: &str| text.chars().next().unwrap_or('X');
    let mut text: String = [
        first(&paterno),
        vowel(&paterno),
        first(&materno),
        first(&nombre),
    ]
    .iter()
    .collect();
    text += &format!(
        "{:02}{:02}{:02}{gender}{state}",
        day.year.rem_euclid(100),
        day.month,
        day.day
    );
    text.extend([consonant(&paterno), consonant(&materno), consonant(&nombre)]);
    if day.year < 2000 {
        text += &random.between(0, 9).to_string();
    } else {
        text.push(
            random
                .pick::<str>(&["A", "B", "C"])
                .chars()
                .next()
                .unwrap_or('A'),
        );
    }
    let digit = curp_check_digit(&text);
    text.push(digit);
    text
}

const RFC_LETTERS: &str = "0123456789ABCDEFGHIJKLMN&OPQRSTUVWXYZ Ñ";

/// Calculates the last character of an RFC of a person from its first 12 characters.
#[must_use]
pub fn rfc_check_digit(first: &str) -> char {
    let sum: usize = first
        .chars()
        .enumerate()
        .map(|(position, letter)| {
            RFC_LETTERS
                .chars()
                .position(|known| known == letter)
                .unwrap_or(0)
                * (13 - position)
        })
        .sum();
    match 11 - sum % 11 {
        11 => '0',
        10 => 'A',
        digit => char::from_digit(u32::try_from(digit).unwrap_or(0), 10).unwrap_or('0'),
    }
}

fn rfc(random: &mut Random, curp: &str) -> String {
    const LETTERS: &[&str] = &[
        "A", "B", "C", "D", "E", "F", "G", "H", "J", "K", "L", "M", "1", "2", "3", "4", "5",
    ];
    let mut text: String = curp.chars().take(10).collect();
    text += random.pick(LETTERS);
    text += random.pick(LETTERS);
    let digit = rfc_check_digit(&text);
    text.push(digit);
    text
}

/// Calculates the last digit of a CLABE from its first 17 digits.
#[must_use]
pub fn clabe_check_digit(first: &str) -> char {
    let sum: u32 = first
        .chars()
        .zip([3, 7, 1].into_iter().cycle())
        .map(|(digit, weight)| digit.to_digit(10).unwrap_or(0) * weight % 10)
        .sum();
    char::from_digit((10 - sum % 10) % 10, 10).unwrap_or('0')
}

/// Invents a valid CLABE.
pub fn clabe(random: &mut Random) -> String {
    let bank = random.pick(&["002", "012", "014", "021", "072"]);
    let mut text = format!(
        "{bank}{:03}{:011}",
        random.between(100, 999),
        random.between(10_000_000, 99_999_999_999)
    );
    let digit = clabe_check_digit(&text);
    text.push(digit);
    text
}

/// Changes the last digit, so that the check digit is wrong.
#[must_use]
pub fn with_wrong_digit(text: &str) -> String {
    let mut letters: Vec<char> = text.chars().collect();
    if let Some(last) = letters.last_mut() {
        let digit = last.to_digit(10).unwrap_or(4);
        *last = char::from_digit((digit + 1) % 10, 10).unwrap_or('0');
    }
    letters.into_iter().collect()
}

/// A day of the calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    /// Year.
    pub year: i32,
    /// Month, from 1.
    pub month: u32,
    /// Day, from 1.
    pub day: u32,
}

impl Day {
    /// Creates a day. The caller gives a day that exists.
    #[must_use]
    pub const fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    /// Days since 1970-01-01.
    #[must_use]
    pub fn number(self) -> i64 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month = (i64::from(self.month) + 9) % 12;
        let day_of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
            - 719_468
    }

    /// The day with this number.
    #[must_use]
    pub fn from_number(number: i64) -> Self {
        let shifted = number + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self {
            year: i32::try_from(year).unwrap_or(0),
            month: u32::try_from(month).unwrap_or(1),
            day: u32::try_from(day).unwrap_or(1),
        }
    }

    /// The day after `days` days.
    #[must_use]
    pub fn plus(self, days: i64) -> Self {
        Self::from_number(self.number() + days)
    }

    /// `2026-03-01`, the form of the truth.
    #[must_use]
    pub fn iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// `01/03/2026`.
    #[must_use]
    pub fn day_first(self) -> String {
        format!("{:02}/{:02}/{:04}", self.day, self.month, self.year)
    }

    /// `03/01/2026`.
    #[must_use]
    pub fn month_first(self) -> String {
        format!("{:02}/{:02}/{:04}", self.month, self.day, self.year)
    }

    /// The number of a spreadsheet with the 1900 system, for days after February 1900.
    #[must_use]
    pub fn serial_1900(self) -> i64 {
        self.number() + 25_569
    }

    /// The number of a spreadsheet with the 1904 system.
    #[must_use]
    pub fn serial_1904(self) -> i64 {
        self.number() + 24_107
    }
}

/// Writes cents as the truth does: `1250.5`, `1250`.
#[must_use]
pub fn cents(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.abs();
    match value % 100 {
        0 => format!("{sign}{}", value / 100),
        rest if rest % 10 == 0 => format!("{sign}{}.{}", value / 100, rest / 10),
        rest => format!("{sign}{}.{rest:02}", value / 100),
    }
}

/// Writes cents with two decimals: `1250.50` with the given mark, and `1,250.50` with a grouping mark.
#[must_use]
pub fn money(value: i64, mark: char, group: Option<char>) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.abs();
    let whole = (value / 100).to_string();
    let mut grouped = String::new();
    for (position, digit) in whole.chars().enumerate() {
        if let Some(group) = group
            && position > 0
            && (whole.len() - position).is_multiple_of(3)
        {
            grouped.push(group);
        }
        grouped.push(digit);
    }
    format!("{sign}{grouped}{mark}{:02}", value % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_digits_follow_the_published_examples() {
        // Examples of the public instructions, with invented people.
        assert_eq!(clabe_check_digit("03218000011835971"), '9');
        assert_eq!(curp_check_digit("HEGG560427MVZRRL0"), '4');
        assert_eq!(rfc_check_digit("GODE561231GR"), '8');
    }

    #[test]
    fn days_go_to_numbers_and_back() {
        assert_eq!(Day::new(1970, 1, 1).number(), 0);
        assert_eq!(Day::new(2026, 3, 1).serial_1900(), 46_082);
        assert_eq!(Day::new(1904, 1, 1).serial_1904(), 0);
        for number in (-40_000..40_000).step_by(37) {
            assert_eq!(Day::from_number(number).number(), number);
        }
    }

    #[test]
    fn money_has_its_marks() {
        assert_eq!(money(123_456_750, '.', Some(',')), "1,234,567.50");
        assert_eq!(money(-5, ',', None), "-0,05");
        assert_eq!(cents(125_050), "1250.5");
        assert_eq!(cents(-300), "-3");
    }
}
