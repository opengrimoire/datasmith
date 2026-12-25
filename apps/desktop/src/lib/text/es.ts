import type {
  ColumnAsk,
  ColumnKind,
  ColumnNotice,
  DateFormat,
  Encoding,
  Evidence,
} from "../api/generated/commands.ts";
import type { Catalog, Texts } from "./en.ts";

const numbers = new Intl.NumberFormat("es-MX");
const lists = new Intl.ListFormat("es-MX", { type: "conjunction" });
const n = (value: number): string => numbers.format(value);
/** A number with its word. */
const some = (value: number, one: string, more: string): string => `${n(value)} ${value === 1 ? one : more}`;
const rows = (value: number): string => some(value, "fila", "filas");
/** The first names of a list, and how many more there are. */
const list = (names: readonly string[]): string => {
  const shown = names.length > 4 ? names.slice(0, 3) : names;
  const more = names.length - shown.length;
  return lists.format(more > 0 ? [...shown, `${n(more)} más`] : shown);
};

const kinds: Record<ColumnKind["type"], string> = {
  raw: "Sin decidir",
  text: "Texto",
  integer: "Número entero",
  decimal: "Número decimal",
  date: "Fecha",
  dateTime: "Fecha y hora",
  time: "Hora",
  boolean: "Sí o no",
};

const formats: Record<DateFormat, string> = {
  yearFirst: "año, mes, día",
  dayFirst: "día, mes, año",
  monthFirst: "mes, día, año",
  named: "el mes con letras",
  serial: "el número de una hoja de cálculo",
};

const evidence: Texts<Evidence> = {
  dayFirst: (it) =>
    `Día, mes, año, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  monthFirst: (it) =>
    `Mes, día, año, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  bothOrders: (it) =>
    `${some(it.day, "valor solo permite", "valores solo permiten")} día, mes, año, y ${n(it.month)} solo mes, día, año.`,
  twoWays: (it) =>
    `${some(it.rows, "valor se puede", "valores se pueden")} leer con el día o con el mes primero.`,
  point: (it) =>
    `El punto separa los decimales, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  comma: (it) =>
    `La coma separa los decimales, porque ${some(it.rows, "valor solo permite", "valores solo permiten")} eso.`,
  bothMarks: (it) =>
    `${some(it.point, "valor tiene", "valores tienen")} punto decimal, y ${n(it.comma)} coma decimal.`,
  groups: (it) =>
    `${some(it.rows, "valor es", "valores son")} como 1,234 o 1.234. El signo puede ser de miles o de decimales.`,
  leadingZeros: (it) =>
    `Texto, porque ${some(it.rows, "valor empieza", "valores empiezan")} con un cero que un número perdería.`,
};

const asks: Texts<ColumnAsk> = {
  dateOrder: () => "¿Qué va primero, el día o el mes?",
  decimalMark: () => "¿Qué signo separa los decimales?",
  mixedFormats: (it) =>
    it.twoWays
      ? "Las fechas están escritas de varias formas, y algunas se pueden leer de dos maneras. ¿Es correcto?"
      : "Las fechas están escritas de varias formas. ¿Es correcto?",
  missingWord: (it) => `¿\u201c${it.word}\u201d significa que falta el valor?`,
  mostly: (it) =>
    `${some(it.rows, "valor es distinto", "valores son distintos")} a los demás. ¿Es el tipo correcto?`,
  percentages: () => "Algunos valores tienen signo de porcentaje. 5% se vuelve 0.05. ¿Es correcto?",
  serialDates: () => "Estos números pueden ser fechas de una hoja de cálculo. ¿Son fechas?",
  century: () => "Los años tienen dos cifras. ¿Es correcto el siglo?",
  yesNo: () => "¿Estas dos palabras significan sí y no?",
  identifier: () => "¿Es un número para hacer cuentas o una clave?",
  misfits: (it) => `${some(it.rows, "valor no coincide", "valores no coinciden")}. ¿Es el tipo correcto?`,
  currencies: () => "Hay varias monedas en esta columna. ¿Es correcto?",
};

const notices: Texts<ColumnNotice> = {
  damagedNumbers: (it) =>
    `${some(it.rows, "valor es", "valores son")} como 1.23E+15. Una hoja de cálculo ya perdió cifras, y solo el archivo original las tiene.`,
  damagedText: (it) =>
    `${some(it.rows, "valor tiene", "valores tienen")} letras dañadas. Se perdieron antes de este archivo.`,
  wrongCheckDigits: (it) =>
    `${some(it.rows, "clave tiene", "claves tienen")} un dígito verificador incorrecto.`,
  formulaErrors: (it) => `${some(it.rows, "celda tiene", "celdas tienen")} un error de fórmula.`,
};

/** Every text of the interface in Spanish, for a reader in Mexico. */
export const es: Catalog = {
  common: {
    app: "DataSmith",
    cancel: "Cancelar",
    close: "Cerrar",
    back: "Volver",
    more: "Más",
    retry: "Intentar de nuevo",
    stop: "Detener",
    undo: "Deshacer",
    redo: "Rehacer",
    nothingFound: "No se encontró nada",
    list,
    quoted: (word: string) => `\u201c${word}\u201d`,
  },
  values: { yes: "Sí", no: "No" },
  settings: {
    title: "Ajustes",
    theme: "Tema",
    language: "Idioma",
    system: "Igual que el sistema",
    light: "Claro",
    dark: "Oscuro",
  },
  projects: {
    title: "Proyectos",
    unnamed: "Proyecto nuevo",
    exampleName: "Tienda de la esquina",
    example: "Probar con un ejemplo",
    openRecipe: "Abrir una receta compartida",
    name: "Nombre",
    opened: "Última vez abierto",
    actions: (name) => `Acciones para ${name}`,
    deleted: "Eliminados",
    restore: "Restaurar",
    open: "Abrir",
    copy: "Hacer una copia",
    copyName: (name) => `${name} (copia)`,
    delete: "Eliminar",
  },
  project: {
    rename: "Cambiar el nombre del proyecto",
    files: "Archivos",
    clean: "Limpiar",
    run: "Guardar",
    questions: (count) => some(count, "pregunta abierta", "preguntas abiertas"),
    leaving: "La base de datos todavía no se guarda",
    leavingStops: "Si sales ahora, el proceso se detiene y la base de datos queda como estaba antes.",
    stay: "Seguir guardando",
    leave: "Detener y salir",
    work: {
      reading: "Leyendo",
      preparing: "Preparando la tabla",
      checking: "Revisando",
      saving: "Guardando",
      finished: "Terminado",
      needsDecision: "Esperando una decisión",
      failed: "Falló",
      cancelled: "Detenido",
    },
    stopped: "La tabla todavía no está completa.",
    goOn: "Continuar",
  },
  files: {
    drop: "Suelta archivos aquí, o",
    choose: "elígelos",
    list: "Archivos",
    waiting: "Nuevos",
    none: "Elige un archivo a la izquierda.",
    already: (name) => `Este archivo tiene el mismo contenido que ${name}, que ya está en el proyecto.`,
    again: (name) => `Esta es otra forma de leer ${name}.`,
    add: (count) => (count === 1 ? "Agregar la tabla" : `Agregar ${n(count)} tablas`),
    replace: "Leerlo de esta forma",
    refuse: "No agregar",
    noTables: "No hay una tabla en este archivo.",
    table: (place) => `Tabla ${n(place)}`,
    namesIn: "Nombres en la",
    namesWithout: "sin nombres",
    row: (place) => `fila ${n(place)}`,
    data: (count, first, last) =>
      `${some(count, "fila", "filas")} de datos, de la ${n(first)} a la ${n(last)}`,
    totals: (count) =>
      `${some(count, "fila es un total o repite", "filas son totales o repiten")} los nombres, y se ${count === 1 ? "va" : "van"} a quitar`,
    separatedBy: "separados por",
    separator: "Separador",
    separators: {
      ",": "coma",
      ";": "punto y coma",
      "\t": "tabulador",
      "|": "barra vertical",
      ":": "dos puntos",
      " ": "espacio",
    },
    oneColumn: "nada",
    lettersIn: "letras en",
    letters: "Letras",
    book: "hoja de cálculo",
    target: "Va a",
    newTable: "una tabla nueva",
    nameOfTable: "Nombre de la tabla",
    sameColumns: (count) => some(count, "columna es igual", "columnas son iguales"),
    similar: (name, count) => `${name} tiene ${n(count)} de estas columnas.`,
    addThere: "Agregar las filas ahí",
    addRows: "Agregar las filas",
    newColumns: (names) => `Solo el archivo tiene: ${names}. Las columnas van al final de la tabla.`,
    goneColumns: (names) => `Solo la tabla tiene: ${names}. Las filas nuevas no tienen valor ahí.`,
    otherWays: (names) => `Quizá están escritas de otra forma que en la tabla: ${names}.`,
    outside: (count) =>
      `${some(count, "fila fuera de las tablas no se va", "filas fuera de las tablas no se van")} a leer:`,
    hiddenSheet: "oculta",
    doubts: {
      letters: "¿Todas las letras se ven bien?",
      header: "¿Esta es la fila con los nombres de las columnas?",
      hiddenRows: (count) =>
        `La hoja de cálculo oculta ${count === null ? "algunas filas" : rows(count)}. ¿Qué hacemos con ellas?`,
      doubtfulTotals: (count) =>
        `${count === null ? "Algunas filas parecen" : some(count, "fila parece", "filas parecen")} el total de otras filas. ¿Qué hacemos con ellas?`,
      singleCells: (count) =>
        `${count === null ? "Algunas filas tienen" : some(count, "fila tiene", "filas tienen")} un solo valor, como un título o una nota. ¿Qué hacemos con ellas?`,
    },
    yes: "Sí",
    choices: { keep: "Conservar", remove: "Quitar", setAside: "Apartar" },
    startHere: "Nombres de las columnas",
    startHereTwo: "Nombres en esta fila y la siguiente",
    startWithout: "Primera fila de datos, sin nombres",
    rawRows: "El archivo tal como es",
    rowActions: (place) => `Acciones para la fila ${n(place)}`,
    before: "Filas anteriores",
    after: "Filas siguientes",
    moreColumns: (count) => some(count, "columna más", "columnas más"),
    lost: "Esta computadora no sabe dónde está el archivo.",
    choosePlace: "Elegir el archivo",
    readAgain: "Cambiar cómo se lee",
    startsIn: (place) => `Los datos empiezan en la fila ${n(place)}`,
  },
  encodings: {
    utf8: "UTF-8",
    utf16Le: "UTF-16",
    utf16Be: "UTF-16 BE",
    windows1252: "Windows-1252",
    windows1250: "Windows-1250",
    dos850: "DOS 850",
    macintosh: "Macintosh",
  } satisfies Record<Encoding, string>,
  clean: {
    noTables: "Primero agrega una tabla en Archivos.",
    rename: "Cambiar el nombre de la tabla",
    allRows: "Todas las filas",
    empty: "Aquí no hay filas.",
    noRows: "La tabla no tiene filas.",
    of: (name, kind) =>
      ({
        fits: `Valores de ${name} que coinciden con el tipo`,
        doesNotFit: `Valores de ${name} que no coinciden con el tipo`,
        missing: `Valores que faltan en ${name}`,
      })[kind],
    until: (step) => `La tabla después de: ${step}`,
    copy: "Copiar",
    copyWithNames: "Copiar con los nombres de las columnas",
    edit: "Cambiar este valor",
    openColumn: "Abrir la columna",
  },
  table: {
    question: "Esta columna tiene una pregunta abierta",
    place: (file, line) => `${file}, fila ${n(line)}`,
    fits: (count) => some(count, "coincide con el tipo", "coinciden con el tipo"),
    doesNotFit: (count) => some(count, "no coincide con el tipo", "no coinciden con el tipo"),
    missing: (count) => some(count, "falta", "faltan"),
  },
  editor: {
    label: "Valor nuevo",
    save: "Cambiar",
    every: "También cambian todos los valores iguales de esta columna.",
    becomes: (text) => `Se vuelve ${text}`,
    misfit: "Esto no coincide con el tipo de la columna.",
    missing: "Se vuelve un valor que falta.",
  },
  steps: {
    label: "Pasos",
    read: "Filas de los archivos",
    byReading: { keep: "Filas conservadas", remove: "Totales y notas", setAside: "Filas dudosas" },
    required: (column) => `Falta ${column}`,
    joined: "Unidas con otras",
    setAside: "apartadas",
    saved: "Se van a guardar",
    quiet: (count) => some(count, "paso sin cambios en las filas", "pasos sin cambios en las filas"),
    hideQuiet: "Mostrar menos pasos",
    actions: (step) => `Acciones para: ${step}`,
    see: "Ver la tabla después de este paso",
    turnOff: "Desactivar",
    turnOn: "Activar",
    remove: "Quitar",
    off: "desactivado",
    rename: (column, name) => `${column} ahora es ${name}`,
    removeColumns: (columns) => `Sin ${columns}`,
    clean: (columns, changes) => `${columns}: ${changes}`,
    cleaned: {
      spaces: "espacios limpios",
      accents: "sin acentos",
      case: { lower: "en minúsculas", upper: "en mayúsculas", words: "con mayúscula en cada palabra" },
    },
    copy: (column, name) => `${name} es una copia de ${column}`,
    join: (columns, name) => `${name} tiene juntas ${columns}`,
    cut: (column, names) => `${column} en partes: ${names}`,
    fill: (columns) => `Las celdas vacías de ${columns} toman el valor de arriba`,
    broken: {
      noColumn: "No hace nada, porque ya no está una columna que necesita.",
      type: "No hace nada, porque una columna que necesita ahora tiene otro tipo.",
      nothingLeft: "No hace nada, porque no quedaría ninguna columna.",
      sameName: "No hace nada, porque otra columna tiene el mismo nombre.",
      filled: "No hace nada, porque esta columna ya toma valores de arriba.",
      other: "No hace nada después de los cambios anteriores.",
    },
    missing: (columns, words) => `${words} en ${columns} significa que falta`,
    missingUnknown: (columns) => `Palabras para valores que faltan en ${columns}`,
    replace: (columns) => `Valores cambiados en ${columns}`,
    setType: (columns, kind) => `${columns}: ${kind.toLowerCase()}`,
    filterKeep: "Conservar solo algunas filas",
    filterRemove: "Quitar algunas filas",
    split: "Una tabla propia",
  },
  column: {
    name: "Nombre",
    type: "Tipo",
    fits: "coinciden con el tipo",
    doesNotFit: "no coinciden con el tipo",
    missing: "faltan",
    order: "Orden de la fecha",
    mark: "Escrito como",
    scale: "Decimales",
    markExample: { point: "Punto, como en 1,234.50", comma: "Coma, como en 1.234,50" },
    written: (formats) => `Formas de escribirla: ${formats}`,
    firstYear: "Primer año de dos cifras",
    years: (first, last) => `Dos cifras significan de ${String(first)} a ${String(last)}`,
    confirm: "Sí, es correcto",
    check: "Revisa cómo se lee esta columna.",
    misfits: "Valores que no coinciden con el tipo",
    misfitChoices: {
      setAside: "Apartar la fila, sin guardarla",
      empty: "Dejar el valor vacío",
      stop: "Detenerse y preguntarme",
    },
    words: "Palabras para un valor que falta",
    wordsNote: "Escribe una y presiona Enter.",
    dropWord: (word) => `Quitar ${word}`,
    noWord: "Es un valor",
    isMissing: "Significa que falta",
    common: "Valores más comunes",
    counted: (values, different) =>
      different === null
        ? some(values, "valor", "valores")
        : `${some(values, "valor", "valores")}, ${some(different, "distinto", "distintos")}`,
    longest: (letters) => `El más largo tiene ${some(letters, "letra", "letras")}`,
  },
  run: {
    title: (tables) =>
      tables === 1 ? "Guardar esta tabla en la base de datos" : "Guardar estas tablas en la base de datos",
    choosePlace: "Cambiar dónde se guarda la base de datos",
    knownBy: "cada fila se reconoce por",
    gets: "cada fila recibe",
    getsWhy: ", para distinguirla de las demás",
    changeKey: (table) => `Cambiar cómo se reconoce cada fila de ${table}`,
    looking: "Buscando qué distingue a cada fila",
    number: "un número nuevo",
    numberName: "número",
    save: "Guardar",
    questions: (count) => `Hay ${some(count, "pregunta abierta", "preguntas abiertas")}.`,
    answer: "Responder",
    repeated: (count, table, columns) =>
      `${some(count, "fila", "filas")} de ${table} no ${count === 1 ? "tiene" : "tienen"} valor en ${columns}, o ${count === 1 ? "repite" : "repiten"} el de otra fila.`,
    repeatedRows: (count, table) =>
      `${some(count, "fila", "filas")} de ${table} no se ${count === 1 ? "distingue" : "distinguen"} de otra fila.`,
    useNumber: "Dar un número a cada fila",
    file: (name) => `${name}:`,
    noTable: (name) => `La tabla ya no está en ${name}.`,
    letters: (name, damaged) =>
      damaged
        ? `Algunas letras de ${name} están dañadas, así que puede haber nombres mal escritos.`
        : `${name} usa otras letras que la última vez, así que los nombres con acentos pueden quedar mal.`,
    unclear: (name) =>
      `${name} tiene más de una tabla que puede ser la de este proyecto. Lee el archivo de nuevo para elegir una.`,
    rowsOutside: (name, now, before) =>
      `${name} tiene ${rows(now)} fuera de sus tablas y la última vez tenía ${n(before)}. No se guardan.`,
    moreTables: (name, now, before) =>
      `${name} tiene ${some(now, "tabla", "tablas")} y la última vez tenía ${n(before)}. Las nuevas no se guardan.`,
    otherOrder: (name, column) =>
      `En ${name}, algunas fechas de ${column} solo tienen sentido con el día y el mes al revés, así que las demás también pueden estar mal.`,
    otherMark: (name, column) =>
      `En ${name}, algunos números de ${column} solo tienen sentido con el otro signo decimal, así que los demás también pueden estar mal.`,
    noColumns: (name, columns) => `Estas columnas ya no están en ${name}: ${columns}.`,
    fewRows: (name, now, before) => `${name} solo tiene ${rows(now)}. La última vez tenía ${n(before)}.`,
    misfits: (table, count) =>
      `${some(count, "fila", "filas")} de ${table} ${count === 1 ? "tiene un valor que no coincide" : "tienen valores que no coinciden"}.`,
    otherDatabase: (name) =>
      `Ya hay una base de datos llamada ${name} y este proyecto no la hizo. Al guardar se reemplaza todo lo que tiene.`,
    changedDatabase: (name) =>
      `Alguien cambió ${name} después de la última vez. Al guardar se reemplazan esos cambios.`,
    seeFile: "Ver el archivo",
    seeRows: "Ver las filas",
    saveFewer: "Guardar con menos filas",
    readAsBefore: "Leerlo como antes",
    withoutRows: "Guardar sin esas filas",
    withoutTables: "Guardar sin las nuevas",
    replace: "Reemplazarla",
    otherPlace: "Elegir otro lugar",
    last: "Guardados anteriores",
    outcomes: {
      started: "En proceso",
      saved: "Guardado",
      needsDecision: "Sin guardar, faltaba una decisión",
      failed: "Sin guardar",
      cancelled: "Detenido",
    },
    causes: {
      questions: "Había preguntas abiertas.",
      file: "No se pudo leer un archivo.",
      shape: "Un archivo era diferente de la última vez.",
      misfits: "Algunos valores no coincidían.",
      key: "Algunas filas no se podían distinguir.",
      destination: "En ese lugar había otra base de datos.",
      write: "No se pudo escribir la base de datos.",
      step: "Algunos valores de los pasos no estaban en esta computadora.",
      program: "La aplicación se cerró antes del final, o algo falló en ella.",
    },
    counts: {
      saved: (count) => some(count, "guardada", "guardadas"),
      joined: (count) => some(count, "unida", "unidas"),
      setAside: (count) => some(count, "apartada", "apartadas"),
      removed: (count) => some(count, "quitada", "quitadas"),
    },
    of: (count) => `de ${rows(count)}`,
  },
  kinds,
  formats,

  evidence,
  asks,
  notices,
  problems: {
    request: "Esta versión de la aplicación no conoce esa acción.",
    nothing_open: "El proyecto ya no está abierto. Ábrelo de nuevo.",
    stale: "Algo cambió en el mismo momento. Revísalo e inténtalo de nuevo.",
    not_there: "Eso ya no está en el proyecto.",
    damaged: "El archivo de este proyecto está dañado. Tus otros archivos no cambiaron.",
    newer: "Una versión más nueva de la aplicación hizo este proyecto. Actualiza la aplicación para abrirlo.",
    changed_outside: "Otro programa cambió la receta de este proyecto. Abre el proyecto de nuevo.",
    in_use: "Este proyecto está abierto en otra ventana.",
    disk_full: "El disco está lleno. Libera espacio e inténtalo de nuevo.",
    folder: "No se pudo usar la carpeta. Revisa que puedas escribir en ella.",
    does_not_fit: "Este cambio no es compatible con los otros pasos, así que nada cambió.",
    name_taken: "Ya hay otra columna con este nombre.",
    needs_header: "Primero indica qué fila tiene los nombres de las columnas.",
    unclear_table: "Más de una tabla del archivo puede ser esta. Lee el archivo de nuevo para elegir una.",
    needs_values:
      "Algunos valores de este proyecto no están en esta computadora. Alguien tiene que escribirlos de nuevo.",
    bad_value: "Un valor no tiene la forma correcta.",
    too_many: "Es demasiado a la vez. Selecciona menos celdas.",
    too_large: "El proyecto sería demasiado grande para abrirlo de nuevo, así que nada cambió.",
    storage: "No se pudieron leer o guardar los datos de trabajo. Tus archivos no cambiaron.",
    resources: "Faltó memoria o espacio en el disco. Tus archivos no cambiaron.",
    stopped: "Detenido.",
    internal: "Algo falló en la aplicación. Tus archivos no cambiaron.",
  },
  destinationProblems: {
    no_folder: "La carpeta de la base de datos no está. Elige otro lugar.",
    not_a_database: "En ese lugar hay un archivo que no es una base de datos. Elige otro nombre.",
    in_use: "Otro programa usa la base de datos. Ciérrala ahí e inténtalo de nuevo.",
    changed:
      "Otro programa cambió la base de datos durante el trabajo. No se reemplazó nada. Inténtalo de nuevo.",
    denied: "El sistema no permite escribir ahí. Elige otro lugar.",
    is_source: "Este es uno de los archivos que lee el proyecto. Elige otro nombre.",
    write: "No se pudo escribir la base de datos. La anterior no cambió.",
  },
  fileProblems: {
    unreadable: "Este archivo no se puede leer como una tabla.",
    gone: "El archivo ya no está en su lugar.",
    locked: "Otro programa usa el archivo. Ciérralo ahí e inténtalo de nuevo.",
    changed: "El archivo cambió mientras se leía. Inténtalo de nuevo.",
    no_table: "No hay una tabla en este archivo.",
    broken: "El archivo está dañado. Intenta exportarlo de nuevo.",
    too_large: "El archivo es más grande de lo que la aplicación puede leer.",
    password: "El archivo tiene contraseña. Guárdalo sin ella e inténtalo de nuevo.",
    unsupported: "La aplicación no puede leer este tipo de archivo. Guárdalo como CSV o XLSX.",
  },
};
