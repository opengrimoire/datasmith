//! Failures without values.

/// A failure of the engine.
///
/// The messages of the engine can quote a cell, a name or a path. So this type keeps only the kind of the failure, and
/// the original error is dropped at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EngineError {
    /// The memory or the space for temporary files is not enough.
    #[error("the engine needs more memory or disk space")]
    Resources,
    /// The working data cannot be opened, or it is not readable.
    #[error("the working data cannot be read")]
    Storage,
    /// A value does not fit where it should go.
    #[error("a value does not fit its type")]
    Value,
    /// Somebody stopped the work.
    #[error("the work was stopped")]
    Interrupted,
    /// Everything else. It is a mistake of the program.
    #[error("the engine could not finish a query")]
    Query,
}

impl From<duckdb::Error> for EngineError {
    fn from(error: duckdb::Error) -> Self {
        let duckdb::Error::DuckDBFailure(_, Some(message)) = error else {
            return Self::Query;
        };
        // Only the text before the first colon has a fixed content.
        match message.split_once(':').map(|(kind, _)| kind.trim()) {
            Some("Out of Memory Error") => Self::Resources,
            Some("IO Error" | "Serialization Error" | "Permission Error") => Self::Storage,
            Some("Conversion Error" | "Constraint Error" | "Out of Range Error") => Self::Value,
            Some("INTERRUPT Error" | "Interrupt Error") => Self::Interrupted,
            _ => Self::Query,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EngineError;
    use duckdb::Connection;

    #[test]
    fn a_failure_does_not_repeat_the_value() {
        let connection = Connection::open_in_memory().unwrap();
        let error = connection
            .execute_batch("SELECT CAST('Planted Person' AS INTEGER)")
            .unwrap_err();
        assert!(
            error.to_string().contains("Planted Person"),
            "this test needs an error with a value"
        );
        let error = EngineError::from(error);
        assert_eq!(error, EngineError::Value);
        assert!(!format!("{error} {error:?}").contains("Planted"));
    }
}
