//! What the words of a header say about its column. A name is only evidence, never a decision.

use ds_recipe::words::words;

/// What a header says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// It names things: a code, a phone, an account.
    Identifier,
    /// The words can name something or measure it, such as "Amount with VAT" or "Saldo de la cuenta".
    IdentifierOrQuantity,
    /// It counts or measures something.
    Quantity,
    /// It says when.
    Date,
    /// A year.
    Year,
    /// Nothing.
    None,
}

const IDENTIFIER: &[&str] = &[
    "key",
    "ref",
    "reference",
    "referencia",
    "serie",
    "serial",
    "matricula",
    "placa",
    "rfc",
    "curp",
    "clabe",
    "nss",
    "dni",
    "ruc",
    "nit",
    "cuit",
    "rut",
    "ssn",
    "vat",
    "iban",
    "swift",
    "ean",
    "upc",
    "isbn",
    "phone",
    "telefono",
    "tel",
    "celular",
    "movil",
    "mobile",
    "fax",
    "whatsapp",
    "extension",
    "ext",
    "zip",
    "zipcode",
    "postcode",
    "postal",
    "cp",
    "cuenta",
    "account",
    "card",
    "tarjeta",
    "poliza",
    "expediente",
    "ticket",
    "lote",
    "pasaporte",
    "passport",
    "transaction",
    "transaccion",
    "barcode",
    "cedula",
];

/// Words for a number that names something: "No. empleado", "invoice number".
const NUMBER: &[&str] = &["no", "num", "numero", "number", "nro", "nr", "n", "no."];

const QUANTITY: &[&str] = &[
    "cantidad",
    "cant",
    "qty",
    "quantity",
    "units",
    "unidades",
    "piezas",
    "pieces",
    "cajas",
    "boxes",
    "count",
    "conteo",
    "stock",
    "existencia",
    "existencias",
    "importe",
    "monto",
    "amount",
    "total",
    "subtotal",
    "precio",
    "price",
    "costo",
    "cost",
    "tarifa",
    "fee",
    "charge",
    "cargo",
    "abono",
    "saldo",
    "balance",
    "salario",
    "sueldo",
    "salary",
    "iva",
    "tax",
    "descuento",
    "discount",
    "presupuesto",
    "budget",
    "real",
    "ventas",
    "sales",
    "ingresos",
    "revenue",
    "gasto",
    "gastos",
    "kilos",
    "kg",
    "peso",
    "weight",
    "litros",
    "liters",
    "metros",
    "meters",
    "km",
    "kwh",
    "horas",
    "hours",
    "minutos",
    "minutes",
    "dias",
    "days",
    "edad",
    "age",
    "seats",
    "asientos",
    "staff",
    "personal",
    "personas",
    "people",
    "poblacion",
    "population",
    "promedio",
    "average",
    "meta",
    "visits",
    "visitas",
    "spent",
    "rent",
    "renta",
    "hectareas",
    "score",
    "calificacion",
    "porcentaje",
];

const DATE: &[&str] = &[
    "fecha",
    "date",
    "day",
    "dia",
    "nacimiento",
    "birth",
    "birthday",
    "dob",
    "vencimiento",
    "ingreso",
    "alta",
    "baja",
    "created",
    "updated",
    "joined",
    "opened",
    "closed",
    "when",
];

/// Names of things in singular. "Cliente" with a number is the number of a client, and "Clientes" is a count.
const THING: &[&str] = &[
    "order",
    "orden",
    "pedido",
    "invoice",
    "factura",
    "receipt",
    "recibo",
    "contract",
    "contrato",
    "employee",
    "empleado",
    "customer",
    "client",
    "cliente",
    "supplier",
    "vendor",
    "proveedor",
    "product",
    "producto",
    "item",
    "articulo",
    "student",
    "alumno",
    "patient",
    "paciente",
    "user",
    "usuario",
    "member",
    "socio",
    "branch",
    "sucursal",
    "store",
    "tienda",
    "warehouse",
    "almacen",
    "project",
    "proyecto",
    "shipment",
    "envio",
];

/// Words that always name something, also beside an amount: "Clave de costo".
const ALWAYS: &[&str] = &[
    "id", "ids", "uuid", "guid", "code", "codigo", "cod", "clave", "cve", "folio", "sku",
];

/// Reads the words of a header.
#[must_use]
pub fn hint(header: &str) -> Hint {
    let words = words(header);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let spaced = words.join(" ");
    if has(&["year", "ano", "anio", "ejercicio"]) {
        return Hint::Year;
    }
    if has(ALWAYS) {
        return Hint::Identifier;
    }
    // "Number of tenders" counts, and "tender number" names.
    let counts = [
        "number of",
        "numero de",
        "no de",
        "num de",
        "count of",
        "cantidad de",
    ];
    if counts.iter().any(|start| spaced.starts_with(start)) {
        let named = ["cuenta", "control", "serie", "telefono"];
        // "No. de máquina" names one, and "No. de máquinas" counts them.
        let one = !spaced.contains(" of ")
            && !spaced.starts_with("cantidad")
            && words.get(2).is_some_and(|word| !word.ends_with('s'))
            && !has(QUANTITY);
        return if one || has(&named) || has(THING) {
            Hint::Identifier
        } else {
            Hint::Quantity
        };
    }
    let quantity = has(QUANTITY);
    // "Staff number" can be a count or the number of a person.
    let ends_with_number = words
        .last()
        .is_some_and(|word| NUMBER.contains(&word.as_str()));
    if spaced == "c p" || has(IDENTIFIER) || ends_with_number {
        return if quantity {
            Hint::IdentifierOrQuantity
        } else {
            Hint::Identifier
        };
    }
    if quantity {
        return Hint::Quantity;
    }
    if has(DATE) {
        return Hint::Date;
    }
    if has(NUMBER) || has(THING) {
        return Hint::Identifier;
    }
    Hint::None
}

#[cfg(test)]
mod tests {
    use super::{Hint, hint};

    #[test]
    fn headers_have_hints() {
        for (header, right) in [
            ("No. empleado", Hint::Identifier),
            ("C.P.", Hint::Identifier),
            ("CustomerID", Hint::Identifier),
            ("Teléfono", Hint::Identifier),
            ("Número de cuenta", Hint::Identifier),
            ("Number of tenders", Hint::Quantity),
            ("Presupuesto Unidades", Hint::Quantity),
            ("Año", Hint::Year),
            ("Fecha de pago", Hint::Date),
            ("Nombre", Hint::None),
            ("Amount in sterling (Incl VAT)", Hint::IdentifierOrQuantity),
            ("Clave de costo", Hint::Identifier),
            ("Clientes", Hint::None),
            ("No. cajas", Hint::Quantity),
            ("No. de máquina", Hint::Identifier),
            ("No. de máquinas", Hint::Quantity),
            ("Número de personal", Hint::Quantity),
        ] {
            assert_eq!(hint(header), right, "{header}");
        }
    }
}
