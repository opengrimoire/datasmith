//! The tokens of the local API. A token is shown one time, when it is made. The folder keeps only its hash, so a
//! person who reads the state cannot use the API with it.

use ds_project::pipeline::{Pipeline, PipelineError};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::{Choice, ConstantTimeEq};

/// The file of the state with the hashes.
const FILE: &str = "tokens";
/// How a token starts, so that a person and a secret scanner know what it is.
const START: &str = "ds_";
/// The random bytes of a token.
const BYTES: usize = 32;
/// The most tokens that a folder keeps.
pub const MOST: usize = 32;

/// What a token allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Right {
    /// Read the tables.
    Read,
    /// Read the tables and start runs.
    Run,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Kept {
    hash: String,
    right: Right,
}

/// Why a token cannot be made.
#[derive(Debug)]
pub enum TokenError {
    /// The folder cannot keep it.
    Folder(PipelineError),
    /// The folder has the most tokens that it keeps.
    TooMany,
    /// The system gives no random bytes.
    Random,
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn hash(token: &str) -> String {
    let bytes: Vec<u8> = Sha256::digest(token.as_bytes()).into_iter().collect();
    hex(&bytes)
}

fn kept(pipeline: &Pipeline) -> Result<Vec<Kept>, PipelineError> {
    Ok(pipeline.read_state(FILE)?.unwrap_or_default())
}

/// Makes a token with a right and gives its text, which nothing keeps.
///
/// # Errors
///
/// When the folder cannot keep its hash or has too many, or the system gives no random bytes.
pub fn create(pipeline: &Pipeline, right: Right) -> Result<String, TokenError> {
    let mut all = kept(pipeline).map_err(TokenError::Folder)?;
    if all.len() >= MOST {
        return Err(TokenError::TooMany);
    }
    let mut bytes = [0_u8; BYTES];
    getrandom::fill(&mut bytes).map_err(|_| TokenError::Random)?;
    let token = format!("{START}{}", hex(&bytes));
    all.push(Kept {
        hash: hash(&token),
        right,
    });
    pipeline
        .write_state(FILE, &all)
        .map_err(TokenError::Folder)?;
    Ok(token)
}

/// Removes all tokens, and says how many there were. A server that runs reads them again for each request.
///
/// # Errors
///
/// When the folder cannot be changed.
pub fn remove_all(pipeline: &Pipeline) -> Result<usize, PipelineError> {
    let count = kept(pipeline)?.len();
    pipeline.remove_state(FILE)?;
    Ok(count)
}

/// How many tokens the folder has.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn count(pipeline: &Pipeline) -> Result<usize, PipelineError> {
    Ok(kept(pipeline)?.len())
}

/// The right of a token, or nothing when the folder does not know it. Every kept hash is compared completely, so
/// the time does not say which one is near.
///
/// # Errors
///
/// When the folder cannot be read.
pub fn right_of(pipeline: &Pipeline, token: &str) -> Result<Option<Right>, PipelineError> {
    let asked = hash(token);
    let mut reads = Choice::from(0);
    let mut runs = Choice::from(0);
    for one in kept(pipeline)? {
        let is_same = one.hash.as_bytes().ct_eq(asked.as_bytes());
        match one.right {
            Right::Read => reads |= is_same,
            Right::Run => runs |= is_same,
        }
    }
    Ok(if bool::from(runs) {
        Some(Right::Run)
    } else if bool::from(reads) {
        Some(Right::Read)
    } else {
        None
    })
}
