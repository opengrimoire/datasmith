//! The report as a page.

use super::{Keys, Named, Report, START, Still};
use crate::dictionary::page::{Escaped, STYLE, happened};
use ds_recipe::copies::Receiver;
use ds_recipe::formula::Language;
use std::fmt::{Display, Formatter, Result, Write};

/// The part of a number that two sums of the same values can differ by.
const SAME: f64 = 1e-9;

/// A count with a comma between each three digits, as Mexico and the United States write it.
struct Count(u64);

impl Display for Count {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        let digits = self.0.to_string();
        for (place, digit) in digits.chars().enumerate() {
            if place > 0 && (digits.len() - place).is_multiple_of(3) {
                out.write_char(',')?;
            }
            out.write_char(digit)?;
        }
        Ok(())
    }
}

/// Columns, one after the other.
struct Columns<'a>(&'a [Named]);

impl Display for Columns<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        for (place, named) in self.0.iter().enumerate() {
            let between = if place == 0 { "" } else { ", " };
            write!(out, "{between}{}", Column(named))?;
        }
        Ok(())
    }
}

/// One column with its table.
struct Column<'a>(&'a Named);

impl Display for Column<'_> {
    fn fmt(&self, out: &mut Formatter<'_>) -> Result {
        let (table, column) = (Escaped(&self.0.table), Escaped(&self.0.column));
        write!(out, "<code>{table}.{column}</code>")
    }
}

/// A page in work. Each text comes in English and in Spanish.
struct Page<'a> {
    out: String,
    report: &'a Report,
    language: Language,
}

type Both<'a> = (&'a str, &'a str);

impl Page<'_> {
    const fn pick<'a>(&self, (english, spanish): Both<'a>) -> &'a str {
        match self.language {
            Language::English => english,
            Language::Spanish => spanish,
        }
    }

    /// The first text for one, the second for more.
    const fn number<'a>(&self, count: u64, one: Both<'a>, more: Both<'a>) -> &'a str {
        self.pick(if count == 1 { one } else { more })
    }

    fn heading(&mut self, texts: Both<'_>) -> Result {
        writeln!(self.out, "<h2>{}</h2>", self.pick(texts))
    }

    fn say(&mut self, english: impl Display, spanish: impl Display) -> Result {
        match self.language {
            Language::English => writeln!(self.out, "<p>{english}</p>"),
            Language::Spanish => writeln!(self.out, "<p>{spanish}</p>"),
        }
    }

    /// "31 of 4,914 people", with the verb that fits the first number.
    fn share(&self, count: u64, verbs: (Both<'_>, Both<'_>)) -> String {
        let all = Count(self.report.people);
        let people = self.number(
            self.report.people,
            ("person", "persona"),
            ("people", "personas"),
        );
        let of = self.pick(("of", "de"));
        let verb = self.number(count, verbs.0, verbs.1);
        format!("{} {of} {all} {people} {verb}", Count(count))
    }

    fn start(&mut self) -> Result {
        let name = Escaped(&self.report.name);
        let title = self.pick((
            "Report of the protected copy",
            "Informe de la copia protegida",
        ));
        let code = self.pick(("en", "es"));
        self.out.write_str(START)?;
        writeln!(
            self.out,
            "<html lang=\"{code}\">\n<head>\n<meta charset=\"utf-8\">"
        )?;
        // The page can load nothing, also when a name gets around the escapes.
        self.out.write_str(
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
             <meta name=\"viewport\" content=\"width=device-width\">\n",
        )?;
        writeln!(self.out, "<title>{title} {name}</title>")?;
        writeln!(
            self.out,
            "<style>\n{STYLE}</style>\n</head>\n<body>\n<main>"
        )?;
        writeln!(self.out, "<h1>{title} {name}</h1>")?;
        self.say(
            "Datasmith made this page with the copy. It has counts and names of columns, and never a value of a row.",
            "Datasmith hizo esta página junto con la copia. Tiene conteos y nombres de columnas, y nunca un valor de \
             una fila.",
        )?;
        let receiver = match self.report.receiver {
            Receiver::Team => (
                "The copy is for people of the same team.",
                "La copia es para personas del mismo equipo.",
            ),
            Receiver::Organization => (
                "The copy is for another organization.",
                "La copia es para otra organización.",
            ),
            Receiver::Everybody => (
                "The copy is for everybody.",
                "La copia es para todo el mundo.",
            ),
        };
        let group = self.report.group;
        self.say(
            format_args!(
                "{} A group of fewer than {group} people counts as small here. This number is a choice, not a rule \
                 of a law.",
                receiver.0
            ),
            format_args!(
                "{} Aquí un grupo de menos de {group} personas cuenta como pequeño. Este número es una decisión, no \
                 una regla de una ley.",
                receiver.1
            ),
        )?;
        self.say(
            "The app does not call a copy anonymous, because no count of a file can prove it. This page says what \
             remains.",
            "La app no llama anónima a una copia, porque ningún conteo de un archivo puede probarlo. Esta página dice \
             lo que queda.",
        )
    }

    fn find(&mut self) -> Result {
        self.heading((
            "Can somebody find a person?",
            "¿Alguien puede encontrar a una persona?",
        ))?;
        let report = self.report;
        let find = &report.find;
        if report.people == 0 {
            return self.say(
                "No table of this copy is about people.",
                "Ninguna tabla de esta copia trata de personas.",
            );
        }
        let people = Count(report.people);
        let word = self.number(report.people, ("person", "persona"), ("people", "personas"));
        self.say(
            format_args!("The copy has {people} {word}."),
            format_args!("La copia tiene {people} {word}."),
        )?;
        if find.descriptions.is_empty() {
            self.say(
                "No column of the copy describes a person, so there are no groups to count.",
                "Ninguna columna de la copia describe a una persona, así que no hay grupos que contar.",
            )?;
        } else {
            self.groups()?;
        }
        if find.left_out.0 > 0 {
            let (gone, rows) = (Count(find.left_out.0), Count(find.left_out.1));
            self.say(
                format_args!(
                    "People that are not in the copy because their group was too small: {gone}. Rows that left with \
                     them: {rows}."
                ),
                format_args!(
                    "Personas que no están en la copia porque su grupo era demasiado pequeño: {gone}. Filas que se \
                     fueron con ellas: {rows}."
                ),
            )?;
        }
        if find.events.is_empty() || find.tried == 0 {
            return Ok(());
        }
        let columns = Columns(&find.events);
        let tried = Count(find.tried);
        let [one, two, three] = find.found.map(Count);
        self.say(
            format_args!(
                "These columns say what happened to a person: {columns}. Somebody can know some of these events from \
                 another place. The app tried it with {tried} people. One known event points to only one person for \
                 {one} of them, two known events for {two}, and three for {three}."
            ),
            format_args!(
                "Estas columnas dicen lo que le pasó a una persona: {columns}. Alguien puede conocer algunos de estos \
                 hechos por otro lado. La app lo probó con {tried} personas. Un hecho conocido señala a una sola \
                 persona en {one} de ellas, dos hechos conocidos en {two} y tres en {three}."
            ),
        )
    }

    /// The groups of people with the same description.
    fn groups(&mut self) -> Result {
        let find = &self.report.find;
        let columns = Columns(&find.descriptions);
        let group = self.report.group;
        self.say(
            format_args!("These columns describe a person: {columns}."),
            format_args!("Estas columnas describen a una persona: {columns}."),
        )?;
        if find.alone == 0 {
            self.say(
                "Nobody is alone: each person has the same values in these columns as another person.",
                "Nadie está solo: cada persona tiene los mismos valores en estas columnas que otra persona.",
            )?;
        } else {
            let alone = self.share(
                find.alone,
                (("is alone", "está sola"), ("are alone", "están solas")),
            );
            self.say(
                format_args!(
                    "{alone}: nobody else has the same values in these columns. Somebody who knows these values of a \
                     person can find their rows."
                ),
                format_args!(
                    "{alone}: nadie más tiene los mismos valores en estas columnas. Quien conozca estos valores de \
                     una persona puede encontrar sus filas."
                ),
            )?;
        }
        if find.few == 0 {
            return self.say(
                format_args!("No group has fewer than {group} people."),
                format_args!("Ningún grupo tiene menos de {group} personas."),
            );
        }
        let few = self.share(find.few, (("is", "está"), ("are", "están")));
        self.say(
            format_args!(
                "{few} in a group of fewer than {group}. This count includes the people that are alone."
            ),
            format_args!(
                "{few} en un grupo de menos de {group}. Este conteo incluye a las personas que están solas."
            ),
        )
    }

    fn join(&mut self) -> Result {
        self.heading((
            "Can somebody join this copy with other data?",
            "¿Alguien puede unir esta copia con otros datos?",
        ))?;
        let report = self.report;
        if !report.join.codes.is_empty() {
            let columns = Columns(&report.join.codes);
            self.say(
                format_args!(
                    "A secret code is in place of each value of these columns: {columns}. The same value has the \
                     same code in all tables of this copy, so the tables still fit together."
                ),
                format_args!(
                    "Hay un código secreto en lugar de cada valor de estas columnas: {columns}. El mismo valor tiene \
                     el mismo código en todas las tablas de esta copia, así que las tablas todavía encajan."
                ),
            )?;
        }
        match report.join.key {
            Keys::Once => self.say(
                "The key of this copy was not kept. No other copy has the same codes or the same secret changes, and \
                 nobody can calculate them again.",
                "La clave de esta copia no se guardó. Ninguna otra copia tiene los mismos códigos ni los mismos \
                 cambios secretos, y nadie puede calcularlos de nuevo.",
            )?,
            Keys::Kept { copies } if copies < 2 => self.say(
                "Only this copy was made with its key. The key is kept: a later copy with the same key has the same \
                 codes, and whoever has both copies can join them. Whoever has the key can calculate the code of a \
                 value, so keep the key away from the copy.",
                "Solo esta copia se hizo con su clave. La clave se guarda: una copia posterior con la misma clave \
                 tiene los mismos códigos, y quien tenga las dos copias puede unirlas. Quien tenga la clave puede \
                 calcular el código de un valor, así que guarda la clave lejos de la copia.",
            )?,
            Keys::Kept { copies } => {
                let copies = Count(copies);
                self.say(
                    format_args!(
                        "Copies made with the same key, with this one: {copies}. A person has the same codes in all \
                         of them, so whoever has two of them can join them. Whoever has the key can calculate the \
                         code of a value, so keep the key away from the copies."
                    ),
                    format_args!(
                        "Copias hechas con la misma clave, con esta: {copies}. Una persona tiene los mismos códigos \
                         en todas, así que quien tenga dos de ellas puede unirlas. Quien tenga la clave puede \
                         calcular el código de un valor, así que guarda la clave lejos de las copias."
                    ),
                )?;
            }
        }
        if report.people == 0 {
            return Ok(());
        }
        let matched = self.share(
            report.join.matched,
            (("can be found", "se puede"), ("can be found", "se pueden")),
        );
        self.say(
            format_args!(
                "{matched} in the copy by somebody who has the original data, without the key. The values that \
                 stayed are enough for it. Other data with the same columns can be joined in the same way."
            ),
            format_args!(
                "{matched} encontrar en la copia si alguien tiene los datos originales, sin la clave. Los valores \
                 que se quedaron bastan para eso. Otros datos con las mismas columnas se pueden unir de la misma \
                 manera."
            ),
        )
    }

    fn learn(&mut self) -> Result {
        self.heading((
            "Can somebody learn something about a person without finding them?",
            "¿Alguien puede saber algo de una persona sin encontrarla?",
        ))?;
        let report = self.report;
        if report.people == 0 {
            return self.say(
                "No table of this copy is about people.",
                "Ninguna tabla de esta copia trata de personas.",
            );
        }
        if report.learn.secrets.is_empty() {
            return self.say(
                "No column of the copy is marked as sensitive.",
                "Ninguna columna de la copia está marcada como sensible.",
            );
        }
        let columns = Columns(&report.learn.secrets);
        self.say(
            format_args!(
                "These columns are sensitive: {columns}. The counts of this page take them for what somebody wants \
                 to learn. Somebody who already knows such a value of a person, for example a colleague who knows a \
                 salary, can use it to find them."
            ),
            format_args!(
                "Estas columnas son sensibles: {columns}. Los conteos de esta página las toman como lo que alguien \
                 quiere averiguar. Quien ya conoce un valor así de una persona, por ejemplo un colega que conoce un \
                 sueldo, puede usarlo para encontrarla."
            ),
        )?;
        if report.learn.same == 0 {
            return self.say(
                "No group of people with the same description has only one value in them.",
                "Ningún grupo de personas con la misma descripción tiene un solo valor en ellas.",
            );
        }
        let same = self.share(report.learn.same, (("is", "está"), ("are", "están")));
        self.say(
            format_args!(
                "{same} in a group where everybody has the same value in one of them. Whoever knows that a person is \
                 in that group knows the value, without finding their rows."
            ),
            format_args!(
                "{same} en un grupo donde todas tienen el mismo valor en una de ellas. Quien sepa que una persona \
                 está en ese grupo conoce el valor, sin encontrar sus filas."
            ),
        )
    }

    fn still(&mut self) -> Result {
        let report = self.report;
        if report.still.is_empty() {
            return Ok(());
        }
        self.heading((
            "What the copy is still good for",
            "Para qué sirve todavía la copia",
        ))?;
        self.say(
            "Each column of the copy beside the original one. For the average and the spread, the page only says how \
             much they changed.",
            "Cada columna de la copia junto a la original. Del promedio y de la dispersión, la página solo dice \
             cuánto cambiaron.",
        )?;
        let heads = [
            ("Column", "Columna"),
            ("Rows with a value", "Filas con valor"),
            ("Different values", "Valores distintos"),
            ("Average", "Promedio"),
            ("Spread", "Dispersión"),
        ];
        self.out
            .write_str("<div class=\"scroll\">\n<table>\n<thead>\n<tr>")?;
        for head in heads {
            write!(self.out, "<th scope=\"col\">{}</th>", self.pick(head))?;
        }
        self.out.write_str("</tr>\n</thead>\n<tbody>\n")?;
        for still in &report.still {
            self.row(still)?;
        }
        self.out.write_str("</tbody>\n</table>\n</div>\n")?;
        for related in &report.related {
            let (one, other) = (Column(&related.one), Escaped(&related.other));
            let (before, now) = related.together;
            self.say(
                format_args!(
                    "How {one} and <code>{other}</code> go together, from -1 to 1: {before:.2} before, {now:.2} now."
                ),
                format_args!(
                    "Cómo van juntas {one} y <code>{other}</code>, de -1 a 1: antes {before:.2}, ahora {now:.2}."
                ),
            )?;
        }
        Ok(())
    }

    fn row(&mut self, still: &Still) -> Result {
        let counts = |(before, now): (u64, u64)| {
            if before == now {
                return Count(now).to_string();
            }
            let (before, now) = (Count(before), Count(now));
            match self.language {
                Language::English => format!("{now}, before {before}"),
                Language::Spanish => format!("{now}, antes {before}"),
            }
        };
        let filled = counts(still.filled);
        let different = counts(still.different);
        let average = still.average.map(|both| self.moved(both));
        let spread = still.spread.map(|both| self.moved(both));
        writeln!(
            self.out,
            "<tr><th scope=\"row\">{}</th><td>{filled}</td><td>{different}</td><td>{}</td><td>{}</td></tr>",
            Column(&still.column),
            average.unwrap_or_default(),
            spread.unwrap_or_default(),
        )
    }

    /// How much a number changed, in whole percent of the old one.
    fn moved(&self, (before, now): (f64, f64)) -> String {
        let same = self.pick(("The same", "Igual"));
        // Sums of the same numbers in another order differ a little.
        if (before - now).abs() <= SAME * before.abs().max(1.0) {
            return same.to_owned();
        }
        if before == 0.0 {
            return self
                .pick(("It was 0 and it is not now", "Era 0 y ya no"))
                .to_owned();
        }
        let percent = ((now - before) / before.abs() * 100.0).round();
        if percent == 0.0 {
            return self
                .pick(("Less than 1% of change", "Menos de 1% de cambio"))
                .to_owned();
        }
        let way = match (percent > 0.0, self.language) {
            (true, Language::English) => "higher",
            (false, Language::English) => "lower",
            (true, Language::Spanish) => "más alto",
            (false, Language::Spanish) => "más bajo",
        };
        format!("{:.0}% {way}", percent.abs())
    }

    fn columns(&mut self) -> Result {
        self.heading(("What happened to each column", "Qué pasó con cada columna"))?;
        let report = self.report;
        let heads = [
            ("Column", "Columna"),
            ("What happened to its values", "Qué pasó con sus valores"),
        ];
        self.out
            .write_str("<div class=\"scroll\">\n<table>\n<thead>\n<tr>")?;
        for head in heads {
            write!(self.out, "<th scope=\"col\">{}</th>", self.pick(head))?;
        }
        self.out.write_str("</tr>\n</thead>\n<tbody>\n")?;
        for (named, changed) in &report.columns {
            writeln!(
                self.out,
                "<tr><th scope=\"row\">{}</th><td>{}</td></tr>",
                Column(named),
                happened(changed.as_ref(), self.language)
            )?;
        }
        self.out.write_str("</tbody>\n</table>\n</div>\n")?;
        if report.removed == 0 {
            return Ok(());
        }
        let removed = Count(report.removed);
        self.say(
            format_args!("Columns of the original that are not in this copy: {removed}."),
            format_args!("Columnas del original que no están en esta copia: {removed}."),
        )
    }

    fn limits(&mut self) -> Result {
        self.heading((
            "What a file alone cannot show",
            "Lo que un archivo solo no puede mostrar",
        ))?;
        let limits = [
            (
                "What the receiver already knows. Somebody who knows more about a person finds them more easily than \
                 these counts say.",
                "Lo que ya sabe quien recibe la copia. Quien sabe más de una persona la encuentra más fácil de lo que \
                 dicen estos conteos.",
            ),
            (
                "Other data that exists now or later, and that somebody can join with this copy.",
                "Otros datos que existen ahora o después, y que alguien puede unir con esta copia.",
            ),
            (
                "Whether a column says more in your context than its name shows.",
                "Si una columna dice más en tu contexto de lo que muestra su nombre.",
            ),
            (
                "How well a moved date hides the true one. Somebody who finds a person and knows one true date of \
                 them knows all their dates. When somebody knows the time that the data covers, such as two years, \
                 few numbers of days are possible for a person with a long history, and the dates themselves help \
                 to find that person. The same holds for a date that many people share, such as a first day. The \
                 hour of a moved date stays.",
                "Qué tan bien esconde una fecha movida a la verdadera. Quien encuentra a una persona y conoce una \
                 fecha verdadera suya conoce todas sus fechas. Cuando alguien sabe qué tiempo cubren los datos, \
                 como dos años, quedan pocos números de días posibles para una persona con una historia larga, y \
                 las fechas mismas ayudan a encontrarla. Lo mismo pasa con una fecha que muchas personas comparten, \
                 como un primer día. La hora de una fecha movida se queda.",
            ),
            (
                "The true value of a changed amount. When the true amounts are round, such as prices, few factors \
                 give round numbers again, and somebody can calculate them. An amount that is not in the copy can \
                 also come back from a total and its other parts.",
                "El valor verdadero de un monto cambiado. Cuando los montos verdaderos son redondos, como los \
                 precios, pocos factores dan otra vez números redondos, y alguien puede calcularlos. Un monto que \
                 no está en la copia también puede volver a partir de un total y sus otras partes.",
            ),
            (
                "Names and other details inside a text. No program finds all of them.",
                "Nombres y otros detalles dentro de un texto. Ningún programa los encuentra todos.",
            ),
            (
                "Whether you are allowed to share this copy. That depends on the purpose, the receiver and your \
                 agreements, not on the file.",
                "Si puedes compartir esta copia. Eso depende del propósito, de quien la recibe y de tus acuerdos, no \
                 del archivo.",
            ),
        ];
        self.out.write_str("<ul>\n")?;
        for limit in limits {
            writeln!(self.out, "<li>{}</li>", self.pick(limit))?;
        }
        self.out.write_str("</ul>\n")
    }
}

pub(super) fn page(report: &Report, language: Language) -> String {
    let mut page = Page {
        out: String::new(),
        report,
        language,
    };
    // Writing to a text never fails.
    let _ = write(&mut page);
    page.out
}

fn write(page: &mut Page<'_>) -> Result {
    page.start()?;
    page.find()?;
    page.join()?;
    page.learn()?;
    page.still()?;
    page.columns()?;
    page.limits()?;
    page.out.write_str("</main>\n</body>\n</html>\n")
}
