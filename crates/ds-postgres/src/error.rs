//! What can go wrong, without any text of the server.

use ds_recipe::ids::ColumnId;
use rustls::{CertificateError, Error as Tls};
use std::io::{self, ErrorKind};

/// Why a server cannot be used. A person can do something about each one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The place has a name with a character that no name can have, or a port that is not one.
    Name,
    /// The shell of this program has settings for Postgres that would change the connection.
    Environment,
    /// No computer has this name.
    NoComputer,
    /// The computer is there, but nothing listens on this port.
    NoServer,
    /// Nothing answered in time.
    NoAnswer,
    /// Something answered that is not Postgres, or it hung up.
    NotPostgres,
    /// The server has no TLS.
    NoTls,
    /// The certificate comes from an authority that this computer does not know.
    Authority,
    /// The certificate is for another computer name.
    OtherComputer,
    /// The certificate is too old, or not valid for another reason.
    Certificate,
    /// The file with the certificate of the authority cannot be read.
    AuthorityFile,
    /// The user or the password is wrong.
    Login,
    /// The server does not accept this user from this computer, or not with this protection.
    NotAllowed,
    /// The server does not have this database.
    NoDatabase,
    /// The server has no free connection, or it starts or stops now.
    Busy,
    /// The server is older than the oldest version that is supported.
    TooOld,
    /// The database keeps its texts in another way than UTF-8.
    Encoding,
    /// The server only reads, because it is a copy of another one.
    ReadOnly,
    /// The database does not have this schema.
    NoSchema,
    /// The user cannot use the schema.
    NoSchemaRight,
    /// The user cannot create tables in the schema, or the schema.
    NoCreateRight,
    /// The user cannot make tables for the time of the work.
    NoTemporaryRight,
}

/// The code of an error of Postgres.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Code([u8; 5]);

impl Code {
    /// The five letters and digits.
    #[must_use]
    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.0).unwrap_or_default()
    }

    /// Reads a code. The text comes from the server, so everything else is refused.
    fn read(text: &str) -> Option<Self> {
        let is_code = text.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let code = text.as_bytes().try_into().ok()?;
        is_code.then_some(Self(code))
    }
}

impl std::fmt::Debug for Code {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Why something with a server did not work. It never has a name or a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PostgresError {
    /// The server cannot be used.
    #[error("the server cannot be used: {0:?}")]
    Refused(Refusal),
    /// The work was stopped.
    #[error("the work was stopped")]
    Stopped,
    /// The connection ended. When it happens at the end of a transaction, nobody knows yet if it was saved.
    #[error("the connection ended")]
    Lost,
    /// Another program uses the tables.
    #[error("another program uses the tables")]
    InUse,
    /// The user has no right for it.
    #[error("the user has no right for it")]
    Denied,
    /// The disk of the server is full.
    #[error("the disk of the server is full")]
    Full,
    /// A value does not fit, or a rule of a table is against it.
    #[error("a value does not fit its table")]
    Value,
    /// A text of this column has a character that Postgres cannot keep, the zero byte.
    #[error("a text has a zero byte: {0:?}")]
    Zero(ColumnId),
    /// A table has too many columns, or a row or a key is too long.
    #[error("a table, a row or a key is too large for the server")]
    TooLarge,
    /// The tables are not as they were.
    #[error("the tables are not as they were")]
    Changed,
    /// Something else in the database needs what would go away.
    #[error("something else in the database needs it")]
    Needed,
    /// Another error of the server.
    #[error("the server cannot do it: {0:?}")]
    Other(Option<Code>),
}

impl From<Refusal> for PostgresError {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<sqlx::Error> for PostgresError {
    fn from(error: sqlx::Error) -> Self {
        let Some(answer) = error.as_database_error() else {
            return match error {
                sqlx::Error::Io(_) | sqlx::Error::Protocol(_) => Self::Lost,
                _ => Self::Other(None),
            };
        };
        let code = answer.code().and_then(|code| Code::read(&code));
        let Some(text) = code.as_ref().map(Code::as_str) else {
            return Self::Other(None);
        };
        match text {
            "57P01" | "57P02" | "57P05" => Self::Lost,
            "55P03" | "55006" | "40P01" | "40001" => Self::InUse,
            "42501" | "25006" => Self::Denied,
            "53100" => Self::Full,
            // The last two are references of others to a row that would go.
            "2BP01" | "23001" | "23503" => Self::Needed,
            _ => match text.get(..2) {
                Some("54") => Self::TooLarge,
                Some("08") => Self::Lost,
                Some("22" | "23") => Self::Value,
                _ => Self::Other(code),
            },
        }
    }
}

/// Why a connection did not start.
pub(crate) fn refusal(error: &sqlx::Error) -> Refusal {
    if let Some(answer) = error.as_database_error() {
        return match answer.code().as_deref() {
            Some("28P01") => Refusal::Login,
            Some("3D000") => Refusal::NoDatabase,
            Some("53300" | "57P03" | "57P01" | "57P02") => Refusal::Busy,
            Some("28000" | "42501") => Refusal::NotAllowed,
            _ => Refusal::NotPostgres,
        };
    }
    match error {
        sqlx::Error::Io(error) => of_input(error),
        // The server said no to TLS. A file that is not a certificate is found before.
        sqlx::Error::Tls(_) => Refusal::NoTls,
        _ => Refusal::NotPostgres,
    }
}

fn of_input(error: &io::Error) -> Refusal {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
    if let Some(Tls::InvalidCertificate(why)) = inner {
        return match why {
            CertificateError::UnknownIssuer => Refusal::Authority,
            CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
                Refusal::OtherComputer
            }
            _ => Refusal::Certificate,
        };
    }
    match error.kind() {
        ErrorKind::ConnectionRefused | ErrorKind::NotFound => Refusal::NoServer,
        ErrorKind::TimedOut | ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => {
            Refusal::NoAnswer
        }
        ErrorKind::PermissionDenied => Refusal::NotAllowed,
        _ => Refusal::NotPostgres,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_code_of_the_server_is_kept() {
        assert_eq!(Code::read("42P01").unwrap().as_str(), "42P01");
        assert!(Code::read("42P0").is_none());
        assert!(Code::read("Ana P").is_none());
        assert!(Code::read("Ana Perez").is_none());
        let error = PostgresError::Other(Code::read("42P01"));
        assert_eq!(error.to_string(), "the server cannot do it: Some(42P01)");
    }

    #[test]
    fn a_connection_that_ends_is_not_another_error() {
        let ended = sqlx::Error::Io(io::Error::from(ErrorKind::ConnectionReset));
        assert_eq!(PostgresError::from(ended), PostgresError::Lost);
        let refused = sqlx::Error::Io(io::Error::from(ErrorKind::ConnectionRefused));
        assert_eq!(refusal(&refused), Refusal::NoServer);
    }

    #[test]
    fn a_certificate_says_what_is_wrong_with_it() {
        let of = |why| {
            let error = io::Error::new(ErrorKind::InvalidData, Tls::InvalidCertificate(why));
            refusal(&sqlx::Error::Io(error))
        };
        assert_eq!(of(CertificateError::UnknownIssuer), Refusal::Authority);
        assert_eq!(
            of(CertificateError::NotValidForName),
            Refusal::OtherComputer
        );
        assert_eq!(of(CertificateError::Expired), Refusal::Certificate);
    }
}
