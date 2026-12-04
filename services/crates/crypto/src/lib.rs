//! Envelope encryption of amounts ([ADR-0007]).
//!
//! Every user owns a [`DataKey`] (DEK) that encrypts their amounts field by field with
//! AES-256-GCM. The DEK is stored *wrapped* (encrypted) by the [`MasterKey`], which lives
//! outside the database. A leaked dump therefore shows only ciphertext, and deleting a
//! user's wrapped DEK makes all their amounts unreadable for good (crypto-shredding),
//! backups included.
//!
//! # Ciphertext format (version 1)
//!
//! ```text
//! byte 0      byte 1        bytes 2..14   bytes 14..
//! +----------+-------------+-------------+-------------------------------+
//! | format=1 | key version | nonce (96b) | AES-256-GCM ciphertext || tag |
//! +----------+-------------+-------------+-------------------------------+
//! ```
//!
//! * The **format** byte lets a future algorithm coexist with this one.
//! * The **key version** byte names the key that sealed the value (the user's DEK
//!   version for fields, the master key version for wrapped DEKs), so keys can be
//!   rotated by re-encrypting lazily.
//! * Nonces are 96 random bits from the OS RNG. With one DEK per user, the number of
//!   messages per key stays far below the 2^32 bound recommended by NIST SP 800-38D.
//!
//! # Associated data
//!
//! Each ciphertext is bound to *where* it lives: the two header bytes plus a
//! domain-separated, length-prefixed encoding of `(owner, table, column, row)` for
//! fields, or `(owner, DEK version)` for wrapped keys. Moving a ciphertext to another
//! row, column or user, or editing its header, makes decryption fail.
//!
//! All primitives come from the `RustCrypto` `aes-gcm` crate; nothing here is
//! hand-rolled beyond the byte layout.
//!
//! [ADR-0007]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0007-app-level-envelope-encryption.md

use std::fmt;
use std::path::Path;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Generate, KeyInit, Nonce, Payload};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Length in bytes of every key handled here (AES-256).
pub const KEY_LEN: usize = 32;

/// The only ciphertext format produced today: AES-256-GCM with a random 96-bit nonce.
pub const FORMAT_V1: u8 = 0x01;

const HEADER_LEN: usize = 2;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Smallest possible sealed value (an empty plaintext): header, nonce and tag.
///
/// The database mirrors this bound in a `CHECK` constraint so a plaintext amount can
/// never be stored by mistake in an encrypted column.
pub const MIN_SEALED_LEN: usize = HEADER_LEN + NONCE_LEN + TAG_LEN;

/// Length of a wrapped data key as stored in `user_keys.wrapped_dek`.
pub const WRAPPED_KEY_LEN: usize = MIN_SEALED_LEN + KEY_LEN;

const FIELD_DOMAIN: &[u8] = b"pfl.field.v1";
const WRAP_DOMAIN: &[u8] = b"pfl.dek-wrap.v1";

/// Errors from key loading, sealing and opening.
///
/// Decryption failures are deliberately collapsed into [`CryptoError::Decrypt`]: telling
/// a wrong key apart from a wrong context or a tampered value would help an attacker.
#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    /// The key file could not be read.
    #[error("the key file could not be read")]
    KeyFile(#[source] std::io::Error),
    /// The key material is not valid standard base64.
    #[error("the key is not valid base64")]
    KeyEncoding,
    /// The decoded key is not exactly 32 bytes long.
    #[error("the key must decode to exactly {KEY_LEN} bytes")]
    KeyLength,
    /// Key version 0 is reserved so that a zeroed header is never valid.
    #[error("key version 0 is reserved")]
    ReservedKeyVersion,
    /// The value is too short or otherwise not a sealed value.
    #[error("the value is not a sealed ciphertext")]
    Malformed,
    /// The value was produced by a format this build does not know.
    #[error("unsupported ciphertext format {0}")]
    UnsupportedFormat(u8),
    /// The value was sealed with another key version than the key supplied.
    #[error("sealed with key version {found}, but key version {expected} was supplied")]
    KeyVersionMismatch {
        /// Version of the key supplied by the caller.
        expected: KeyVersion,
        /// Version recorded in the ciphertext header.
        found: KeyVersion,
    },
    /// A context label (table or column name) is longer than 65,535 bytes.
    #[error("a context label is too long")]
    ContextTooLong,
    /// Authentication failed: wrong key, wrong context or tampered ciphertext.
    #[error("decryption failed")]
    Decrypt,
    /// The AEAD refused to encrypt (only possible for absurdly long inputs).
    #[error("encryption failed")]
    Encrypt,
}

/// Version of a key, recorded in every ciphertext header. Version 0 is reserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyVersion(u8);

impl KeyVersion {
    /// The version given to the first key of each kind.
    pub const INITIAL: Self = Self(1);

    /// Wraps a raw version number, rejecting the reserved value 0.
    pub fn new(version: u8) -> Result<Self, CryptoError> {
        if version == 0 {
            Err(CryptoError::ReservedKeyVersion)
        } else {
            Ok(Self(version))
        }
    }

    /// The raw version number.
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl fmt::Display for KeyVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl TryFrom<i16> for KeyVersion {
    type Error = CryptoError;

    /// Converts the `smallint` key-version columns stored in Postgres.
    fn try_from(value: i16) -> Result<Self, Self::Error> {
        u8::try_from(value)
            .map_err(|_| CryptoError::ReservedKeyVersion)
            .and_then(Self::new)
    }
}

impl From<KeyVersion> for i16 {
    fn from(version: KeyVersion) -> Self {
        Self::from(version.0)
    }
}

/// Where an encrypted field lives. It becomes the associated data of the ciphertext, so
/// a value only decrypts in the exact `(owner, table, column, row)` it was sealed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldContext<'a> {
    /// The user whose data key seals the value.
    pub owner: Uuid,
    /// Table holding the value, e.g. `ledger_entries`.
    pub table: &'a str,
    /// Column holding the value, e.g. `quantity_enc`.
    pub column: &'a str,
    /// Primary key of the row holding the value.
    pub row: Uuid,
}

impl FieldContext<'_> {
    fn associated_data(&self, header: [u8; HEADER_LEN]) -> Result<Vec<u8>, CryptoError> {
        let mut aad = Vec::with_capacity(
            HEADER_LEN + FIELD_DOMAIN.len() + 2 * 16 + 4 + self.table.len() + self.column.len(),
        );
        aad.extend_from_slice(&header);
        aad.extend_from_slice(FIELD_DOMAIN);
        aad.extend_from_slice(self.owner.as_bytes());
        push_length_prefixed(&mut aad, self.table)?;
        push_length_prefixed(&mut aad, self.column)?;
        aad.extend_from_slice(self.row.as_bytes());
        Ok(aad)
    }
}

/// Length-prefixing keeps the encoding unambiguous: ("ab", "c") never collides with ("a", "bc").
fn push_length_prefixed(out: &mut Vec<u8>, label: &str) -> Result<(), CryptoError> {
    let len = u16::try_from(label.len()).map_err(|_| CryptoError::ContextTooLong)?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(label.as_bytes());
    Ok(())
}

fn wrap_associated_data(header: [u8; HEADER_LEN], owner: Uuid, dek_version: KeyVersion) -> Vec<u8> {
    let mut aad = Vec::with_capacity(HEADER_LEN + WRAP_DOMAIN.len() + 16 + 1);
    aad.extend_from_slice(&header);
    aad.extend_from_slice(WRAP_DOMAIN);
    aad.extend_from_slice(owner.as_bytes());
    aad.push(dek_version.get());
    aad
}

/// Raw key bytes, wiped from memory when dropped.
type KeyBytes = Zeroizing<[u8; KEY_LEN]>;

fn random_key() -> KeyBytes {
    Zeroizing::new(<[u8; KEY_LEN]>::generate())
}

/// Length in bytes of a one-time token ([`random_token`]).
pub const TOKEN_LEN: usize = 32;

/// 256 random bits from the OS RNG: the secret behind a session cookie, a magic link,
/// an enrollment link or an invite link. Only its SHA-256 is ever stored.
pub fn random_token() -> [u8; TOKEN_LEN] {
    <[u8; TOKEN_LEN]>::generate()
}

/// Seals `plaintext` under `key` and returns `header || nonce || ciphertext || tag`.
fn seal(
    key: &KeyBytes,
    version: KeyVersion,
    associated_data: impl FnOnce([u8; HEADER_LEN]) -> Result<Vec<u8>, CryptoError>,
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let header = [FORMAT_V1, version.get()];
    let aad = associated_data(header)?;
    let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| CryptoError::KeyLength)?;
    let nonce = Nonce::<Aes256Gcm>::generate();
    let sealed = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| CryptoError::Encrypt)?;

    let mut out = Vec::with_capacity(HEADER_LEN + NONCE_LEN + sealed.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(nonce.as_slice());
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// Opens a value produced by [`seal`], checking its format and key version first.
fn open(
    key: &KeyBytes,
    version: KeyVersion,
    associated_data: impl FnOnce([u8; HEADER_LEN]) -> Result<Vec<u8>, CryptoError>,
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let found = sealed_key_version(sealed)?;
    if found != version {
        return Err(CryptoError::KeyVersionMismatch {
            expected: version,
            found,
        });
    }
    let header = [FORMAT_V1, version.get()];
    let (nonce, ciphertext) = sealed[HEADER_LEN..].split_at(NONCE_LEN);
    let nonce = Nonce::<Aes256Gcm>::try_from(nonce).map_err(|_| CryptoError::Malformed)?;
    let aad = associated_data(header)?;
    let cipher = Aes256Gcm::new_from_slice(key.as_slice()).map_err(|_| CryptoError::KeyLength)?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad: &aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| CryptoError::Decrypt)
}

/// Reads the key version from a sealed value's header without decrypting it.
///
/// Callers use it to pick the right key during a rotation.
pub fn sealed_key_version(sealed: &[u8]) -> Result<KeyVersion, CryptoError> {
    if sealed.len() < MIN_SEALED_LEN {
        return Err(CryptoError::Malformed);
    }
    match sealed[0] {
        FORMAT_V1 => KeyVersion::new(sealed[1]).map_err(|_| CryptoError::Malformed),
        other => Err(CryptoError::UnsupportedFormat(other)),
    }
}

/// The server-wide key that wraps every user's [`DataKey`].
///
/// It never lives in the database or the repository. It is read from a file mounted as
/// a container secret (`APP_MASTER_KEY_FILE`) holding 32 random bytes in standard
/// base64, e.g. the output of `openssl rand -base64 32`. Losing it loses every amount,
/// so it is backed up separately ([ADR-0019]).
///
/// [ADR-0019]: https://github.com/Plouplou37/PortFriendLio/blob/main/docs/adr/0019-backups-and-master-key.md
pub struct MasterKey {
    version: KeyVersion,
    key: KeyBytes,
}

impl MasterKey {
    /// Decodes a base64 key (surrounding whitespace, such as a trailing newline, is ignored).
    pub fn from_base64(version: KeyVersion, encoded: &str) -> Result<Self, CryptoError> {
        // Decode into a fixed, zeroized buffer so no copy of the key lingers on the heap.
        let mut buffer = Zeroizing::new([0_u8; KEY_LEN + 3]);
        let written = BASE64
            .decode_slice(encoded.trim().as_bytes(), buffer.as_mut_slice())
            .map_err(|_| CryptoError::KeyEncoding)?;
        if written != KEY_LEN {
            return Err(CryptoError::KeyLength);
        }
        let mut key = Zeroizing::new([0_u8; KEY_LEN]);
        key.copy_from_slice(&buffer[..KEY_LEN]);
        Ok(Self { version, key })
    }

    /// Reads a base64 key from a file, typically a Docker secret under `/run/secrets`.
    pub fn from_file(version: KeyVersion, path: &Path) -> Result<Self, CryptoError> {
        let contents = Zeroizing::new(std::fs::read_to_string(path).map_err(CryptoError::KeyFile)?);
        Self::from_base64(version, &contents)
    }

    /// Generates a fresh random master key (tests and tooling).
    pub fn generate(version: KeyVersion) -> Self {
        Self {
            version,
            key: random_key(),
        }
    }

    /// The version recorded in every key this master key wraps.
    pub fn version(&self) -> KeyVersion {
        self.version
    }

    /// Wraps `dek` for storage in `user_keys`, bound to its owner and DEK version.
    pub fn wrap(&self, dek: &DataKey, owner: Uuid) -> Result<WrappedKey, CryptoError> {
        let dek_version = dek.version;
        seal(
            &self.key,
            self.version,
            |header| Ok(wrap_associated_data(header, owner, dek_version)),
            dek.key.as_slice(),
        )
        .map(WrappedKey)
    }

    /// Unwraps a stored data key. Fails if the bytes were moved to another owner or
    /// relabelled with another DEK version, or if this is not the master key that wrapped it.
    pub fn unwrap(
        &self,
        wrapped: &[u8],
        owner: Uuid,
        dek_version: KeyVersion,
    ) -> Result<DataKey, CryptoError> {
        let plaintext = open(
            &self.key,
            self.version,
            |header| Ok(wrap_associated_data(header, owner, dek_version)),
            wrapped,
        )?;
        let mut key = Zeroizing::new([0_u8; KEY_LEN]);
        if plaintext.len() != KEY_LEN {
            return Err(CryptoError::KeyLength);
        }
        key.copy_from_slice(&plaintext);
        Ok(DataKey {
            version: dek_version,
            key,
        })
    }
}

impl fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MasterKey")
            .field("version", &self.version)
            .field("key", &"[REDACTED]")
            .finish()
    }
}

/// A user's data encryption key (DEK). Seals and opens that user's amounts.
///
/// It only exists in memory: at rest it is a [`WrappedKey`]. Deleting the wrapped copy
/// is crypto-shredding.
pub struct DataKey {
    version: KeyVersion,
    key: KeyBytes,
}

impl DataKey {
    /// Generates a fresh random data key for a new user (or a key rotation).
    pub fn generate(version: KeyVersion) -> Self {
        Self {
            version,
            key: random_key(),
        }
    }

    /// The version written into every value this key seals.
    pub fn version(&self) -> KeyVersion {
        self.version
    }

    /// Encrypts one field value, bound to where it is stored.
    pub fn encrypt(
        &self,
        plaintext: &[u8],
        context: &FieldContext<'_>,
    ) -> Result<Vec<u8>, CryptoError> {
        seal(
            &self.key,
            self.version,
            |header| context.associated_data(header),
            plaintext,
        )
    }

    /// Decrypts one field value. The plaintext is wiped from memory when dropped.
    pub fn decrypt(
        &self,
        sealed: &[u8],
        context: &FieldContext<'_>,
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        open(
            &self.key,
            self.version,
            |header| context.associated_data(header),
            sealed,
        )
    }
}

impl fmt::Debug for DataKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DataKey")
            .field("version", &self.version)
            .field("key", &"[REDACTED]")
            .finish()
    }
}

/// A [`DataKey`] sealed by the [`MasterKey`]: the bytes stored in `user_keys.wrapped_dek`.
#[derive(Clone, PartialEq, Eq)]
pub struct WrappedKey(Vec<u8>);

impl WrappedKey {
    /// The bytes to store.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Consumes the wrapper and returns the bytes to store.
    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

impl fmt::Debug for WrappedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WrappedKey({} bytes)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    const ROW: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0001);
    const OTHER_ROW: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0002);
    const CAMILLE: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_00ca);
    const HUGO: Uuid = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_00b0);

    fn context(row: Uuid) -> FieldContext<'static> {
        FieldContext {
            owner: CAMILLE,
            table: "ledger_entries",
            column: "quantity_enc",
            row,
        }
    }

    #[test]
    fn random_tokens_are_32_bytes_and_never_repeat() {
        let tokens: std::collections::HashSet<[u8; TOKEN_LEN]> =
            (0..1000).map(|_| random_token()).collect();
        assert_eq!(tokens.len(), 1000);
        assert!(!tokens.contains(&[0; TOKEN_LEN]));
    }

    #[test]
    fn field_round_trip() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"12.5", &context(ROW)).unwrap();
        assert_eq!(sealed.len(), MIN_SEALED_LEN + 4);
        assert_eq!(sealed[0], FORMAT_V1);
        assert_eq!(sealed[1], 1);
        assert_eq!(
            dek.decrypt(&sealed, &context(ROW)).unwrap().as_slice(),
            b"12.5"
        );
    }

    #[test]
    fn empty_plaintext_round_trips() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"", &context(ROW)).unwrap();
        assert_eq!(sealed.len(), MIN_SEALED_LEN);
        assert!(dek.decrypt(&sealed, &context(ROW)).unwrap().is_empty());
    }

    #[test]
    fn same_plaintext_never_gives_same_ciphertext() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let a = dek.encrypt(b"100", &context(ROW)).unwrap();
        let b = dek.encrypt(b"100", &context(ROW)).unwrap();
        assert_ne!(a, b, "nonces must be random");
    }

    #[test]
    fn any_tampered_byte_is_detected() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"1234.56", &context(ROW)).unwrap();
        for index in 0..sealed.len() {
            let mut tampered = sealed.clone();
            tampered[index] ^= 0x01;
            assert!(
                dek.decrypt(&tampered, &context(ROW)).is_err(),
                "flipping byte {index} went unnoticed"
            );
        }
    }

    #[test]
    fn truncated_or_garbage_input_is_rejected() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"42", &context(ROW)).unwrap();
        assert!(matches!(
            dek.decrypt(&sealed[..MIN_SEALED_LEN - 1], &context(ROW)),
            Err(CryptoError::Malformed)
        ));
        assert!(matches!(
            dek.decrypt(b"12.5", &context(ROW)),
            Err(CryptoError::Malformed)
        ));
        let mut unknown_format = sealed.clone();
        unknown_format[0] = 0x02;
        assert!(matches!(
            dek.decrypt(&unknown_format, &context(ROW)),
            Err(CryptoError::UnsupportedFormat(2))
        ));
    }

    #[test]
    fn ciphertext_cannot_move_to_another_row_column_table_or_owner() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"10", &context(ROW)).unwrap();
        let elsewhere = [
            FieldContext {
                row: OTHER_ROW,
                ..context(ROW)
            },
            FieldContext {
                column: "price_enc",
                ..context(ROW)
            },
            FieldContext {
                table: "positions",
                ..context(ROW)
            },
            FieldContext {
                owner: HUGO,
                ..context(ROW)
            },
        ];
        for wrong in elsewhere {
            assert!(
                matches!(dek.decrypt(&sealed, &wrong), Err(CryptoError::Decrypt)),
                "decrypted under {wrong:?}"
            );
        }
    }

    #[test]
    fn context_encoding_is_unambiguous() {
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let split_one = FieldContext {
            table: "ab",
            column: "c",
            ..context(ROW)
        };
        let split_two = FieldContext {
            table: "a",
            column: "bc",
            ..context(ROW)
        };
        let sealed = dek.encrypt(b"7", &split_one).unwrap();
        assert!(dek.decrypt(&sealed, &split_two).is_err());
    }

    #[test]
    fn wrong_data_key_fails() {
        let sealed = DataKey::generate(KeyVersion::INITIAL)
            .encrypt(b"5000", &context(ROW))
            .unwrap();
        let other = DataKey::generate(KeyVersion::INITIAL);
        assert!(matches!(
            other.decrypt(&sealed, &context(ROW)),
            Err(CryptoError::Decrypt)
        ));
    }

    #[test]
    fn key_version_mismatch_is_reported_before_decrypting() {
        let sealed = DataKey::generate(KeyVersion::INITIAL)
            .encrypt(b"1", &context(ROW))
            .unwrap();
        let v2 = DataKey::generate(KeyVersion::new(2).unwrap());
        assert!(matches!(
            v2.decrypt(&sealed, &context(ROW)),
            Err(CryptoError::KeyVersionMismatch { .. })
        ));
        assert_eq!(sealed_key_version(&sealed).unwrap(), KeyVersion::INITIAL);
    }

    #[test]
    fn wrap_unwrap_round_trip() {
        let master = MasterKey::generate(KeyVersion::INITIAL);
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"99.95", &context(ROW)).unwrap();

        let wrapped = master.wrap(&dek, CAMILLE).unwrap();
        assert_eq!(wrapped.as_bytes().len(), WRAPPED_KEY_LEN);
        let unwrapped = master
            .unwrap(wrapped.as_bytes(), CAMILLE, KeyVersion::INITIAL)
            .unwrap();
        assert_eq!(
            unwrapped
                .decrypt(&sealed, &context(ROW))
                .unwrap()
                .as_slice(),
            b"99.95"
        );
    }

    #[test]
    fn wrapped_key_is_bound_to_owner_version_and_master_key() {
        let master = MasterKey::generate(KeyVersion::INITIAL);
        let wrapped = master
            .wrap(&DataKey::generate(KeyVersion::INITIAL), CAMILLE)
            .unwrap();

        assert!(
            master
                .unwrap(wrapped.as_bytes(), HUGO, KeyVersion::INITIAL)
                .is_err()
        );
        assert!(
            master
                .unwrap(wrapped.as_bytes(), CAMILLE, KeyVersion::new(2).unwrap())
                .is_err()
        );
        let other_master = MasterKey::generate(KeyVersion::INITIAL);
        assert!(
            other_master
                .unwrap(wrapped.as_bytes(), CAMILLE, KeyVersion::INITIAL)
                .is_err()
        );
    }

    #[test]
    fn shredded_key_leaves_amounts_unreadable() {
        let master = MasterKey::generate(KeyVersion::INITIAL);
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let sealed = dek.encrypt(b"25000", &context(ROW)).unwrap();
        let wrapped = master.wrap(&dek, CAMILLE).unwrap();

        // Account deletion: the wrapped DEK row is deleted and the in-memory key dropped.
        drop(wrapped);
        drop(dek);

        // Nothing the server still holds can open the value: not a fresh key, not the
        // master key applied to another user's wrapped key.
        let hugo_wrapped = master
            .wrap(&DataKey::generate(KeyVersion::INITIAL), HUGO)
            .unwrap();
        let hugo_key = master
            .unwrap(hugo_wrapped.as_bytes(), HUGO, KeyVersion::INITIAL)
            .unwrap();
        assert!(hugo_key.decrypt(&sealed, &context(ROW)).is_err());
        assert!(
            DataKey::generate(KeyVersion::INITIAL)
                .decrypt(&sealed, &context(ROW))
                .is_err()
        );
    }

    #[test]
    fn master_key_loads_from_a_secret_file_with_trailing_newline() {
        let key = BASE64.encode([7_u8; KEY_LEN]);
        for contents in [format!("{key}\n"), format!("{key}\r\n"), key.clone()] {
            let mut file = tempfile::NamedTempFile::new().unwrap();
            file.write_all(contents.as_bytes()).unwrap();
            let master = MasterKey::from_file(KeyVersion::INITIAL, file.path()).unwrap();
            assert_eq!(master.key.as_slice(), &[7_u8; KEY_LEN]);
        }
    }

    #[test]
    fn master_key_rejects_bad_material() {
        let short = BASE64.encode([1_u8; 16]);
        let long = BASE64.encode([1_u8; 33]);
        assert!(matches!(
            MasterKey::from_base64(KeyVersion::INITIAL, &short),
            Err(CryptoError::KeyLength)
        ));
        assert!(matches!(
            MasterKey::from_base64(KeyVersion::INITIAL, &long),
            Err(CryptoError::KeyEncoding | CryptoError::KeyLength)
        ));
        assert!(matches!(
            MasterKey::from_base64(KeyVersion::INITIAL, "not base64 at all!"),
            Err(CryptoError::KeyEncoding)
        ));
        assert!(matches!(
            MasterKey::from_file(KeyVersion::INITIAL, Path::new("/definitely/missing/key")),
            Err(CryptoError::KeyFile(_))
        ));
    }

    #[test]
    fn key_version_zero_is_reserved() {
        assert!(KeyVersion::new(0).is_err());
        assert!(KeyVersion::try_from(0_i16).is_err());
        assert!(KeyVersion::try_from(256_i16).is_err());
        assert_eq!(KeyVersion::try_from(3_i16).unwrap().get(), 3);
        assert_eq!(i16::from(KeyVersion::INITIAL), 1);
    }

    #[test]
    fn debug_output_never_shows_key_material() {
        let encoded = BASE64.encode([0xAB_u8; KEY_LEN]);
        let master = MasterKey::from_base64(KeyVersion::INITIAL, &encoded).unwrap();
        let dek = DataKey::generate(KeyVersion::INITIAL);
        let wrapped = master.wrap(&dek, CAMILLE).unwrap();
        for rendered in [
            format!("{master:?}"),
            format!("{dek:?}"),
            format!("{wrapped:?}"),
        ] {
            assert!(!rendered.contains(&encoded));
            assert!(
                !rendered.contains("171"),
                "raw key bytes leaked: {rendered}"
            );
            assert!(!rendered.to_lowercase().contains("ab, ab"));
        }
        assert!(format!("{master:?}").contains("[REDACTED]"));
        assert!(format!("{dek:?}").contains("[REDACTED]"));
    }
}
