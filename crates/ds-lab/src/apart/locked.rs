//! A workbook with a password: a container of old Office files with an encrypted package inside.

use crate::random::Random;

const SECTOR: usize = 512;
const END_OF_CHAIN: u32 = 0xffff_fffe;
const FREE: u32 = 0xffff_ffff;
const OWN_CHAIN: u32 = 0xffff_fffd;

/// Streams under this size go to another place in the container, so both streams have at least this size.
const SMALLEST: usize = 4096;

/// Writes the container. Its package is noise, because nobody can open it without the password.
pub(super) fn workbook(random: &mut Random) -> Vec<u8> {
    let information = information();
    let package = package(random);
    let first = information.len() / SECTOR;
    let folder = first + package.len() / SECTOR;
    let chains = folder + 1;

    let mut out = header(folder, chains);
    out.extend(&information);
    out.extend(&package);
    entry(&mut out, "Root Entry", 5, [FREE, 1], END_OF_CHAIN, 0);
    entry(
        &mut out,
        "EncryptionInfo",
        2,
        [2, FREE],
        0,
        information.len(),
    );
    entry(
        &mut out,
        "EncryptedPackage",
        2,
        [FREE, FREE],
        number(first),
        package.len(),
    );
    entry(&mut out, "", 0, [FREE, FREE], 0, 0);

    let mut table: Vec<u32> = (1..=folder).map(number).collect();
    table[first - 1] = END_OF_CHAIN;
    table[folder - 1] = END_OF_CHAIN;
    table.extend([END_OF_CHAIN, OWN_CHAIN]);
    table.resize(SECTOR / 4, FREE);
    out.extend(table.iter().flat_map(|sector| sector.to_le_bytes()));
    out
}

fn number(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(FREE)
}

/// How the package was encrypted, as Excel writes it. The values of the key are only zeros.
fn information() -> Vec<u8> {
    const SALT: &str = "AAAAAAAAAAAAAAAAAAAAAA==";
    const LONG: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    let method = format!(
        "saltSize=\"16\" blockSize=\"16\" keyBits=\"256\" hashSize=\"64\" cipherAlgorithm=\"AES\" cipherChaining=\"ChainingModeCBC\" hashAlgorithm=\"SHA512\" saltValue=\"{SALT}\""
    );
    let text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n<encryption xmlns=\"http://schemas.microsoft.com/office/2006/encryption\" xmlns:p=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\"><keyData {method}/><dataIntegrity encryptedHmacKey=\"{LONG}\" encryptedHmacValue=\"{LONG}\"/><keyEncryptors><keyEncryptor uri=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\"><p:encryptedKey spinCount=\"100000\" {method} encryptedVerifierHashInput=\"{SALT}\" encryptedVerifierHashValue=\"{LONG}\" encryptedKeyValue=\"{LONG}\"/></keyEncryptor></keyEncryptors></encryption>"
    );
    let mut bytes = vec![4, 0, 4, 0, 0x40, 0, 0, 0];
    bytes.extend(text.as_bytes());
    bytes.resize(SMALLEST, b' ');
    bytes
}

/// The size of the real content, and then noise. It fills complete sectors.
fn package(random: &mut Random) -> Vec<u8> {
    let mut bytes = 8170_u64.to_le_bytes().to_vec();
    while bytes.len() < 2 * SMALLEST {
        bytes.extend(random.bits().to_le_bytes());
    }
    bytes
}

fn header(folder: usize, chains: usize) -> Vec<u8> {
    let mut out = vec![0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
    out.extend([0; 16]);
    out.extend([0x3e, 0, 3, 0, 0xfe, 0xff, 9, 0, 6, 0]);
    out.extend([0; 10]);
    for value in [
        1,
        number(folder),
        0,
        number(SMALLEST),
        END_OF_CHAIN,
        0,
        END_OF_CHAIN,
        0,
        number(chains),
    ] {
        out.extend(value.to_le_bytes());
    }
    out.resize(SECTOR, 0xff);
    out
}

/// One entry of the folder. The links are the next entry on the right, and the child.
fn entry(out: &mut Vec<u8>, name: &str, kind: u8, links: [u32; 2], start: u32, size: usize) {
    let begin = out.len();
    out.extend(name.encode_utf16().flat_map(u16::to_le_bytes));
    out.resize(begin + 64, 0);
    let length = if name.is_empty() {
        0
    } else {
        (name.len() + 1) * 2
    };
    out.extend(u16::try_from(length).unwrap_or(0).to_le_bytes());
    out.extend([kind, 1]);
    out.extend(FREE.to_le_bytes());
    out.extend(links[0].to_le_bytes());
    out.extend(links[1].to_le_bytes());
    out.resize(begin + 116, 0);
    out.extend(start.to_le_bytes());
    out.extend(number(size).to_le_bytes());
    out.extend([0; 4]);
}
