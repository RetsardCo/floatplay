use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 4] = b"FPLY";
pub const SAVE_VERSION: u16 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    Io(String),
    BadMagic,
    UnsupportedVersion(u16),
    ChecksumMismatch,
    UnexpectedEof,
    InvalidData,
}

pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(512),
        }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    pub fn write_bool(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }

    pub fn write_u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_f32(&mut self, v: f32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.write_u32(bytes.len() as u32);
        self.buf.extend_from_slice(bytes);
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SaveError> {
        if self.pos + n > self.data.len() {
            return Err(SaveError::UnexpectedEof);
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    pub fn read_u8(&mut self) -> Result<u8, SaveError> {
        Ok(self.take(1)?[0])
    }

    pub fn read_bool(&mut self) -> Result<bool, SaveError> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(SaveError::InvalidData),
        }
    }

    pub fn read_u16(&mut self) -> Result<u16, SaveError> {
        let b: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| SaveError::UnexpectedEof)?;
        Ok(u16::from_le_bytes(b))
    }

    pub fn read_u32(&mut self) -> Result<u32, SaveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SaveError::UnexpectedEof)?;
        Ok(u32::from_le_bytes(b))
    }

    pub fn read_i32(&mut self) -> Result<i32, SaveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SaveError::UnexpectedEof)?;
        Ok(i32::from_le_bytes(b))
    }

    pub fn read_u64(&mut self) -> Result<u64, SaveError> {
        let b: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| SaveError::UnexpectedEof)?;
        Ok(u64::from_le_bytes(b))
    }

    pub fn read_f32(&mut self) -> Result<f32, SaveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| SaveError::UnexpectedEof)?;
        let val = f32::from_le_bytes(b);
        if !val.is_finite() {
            return Err(SaveError::InvalidData);
        }
        Ok(val)
    }

    pub fn read_bytes(&mut self, max_len: usize) -> Result<&'a [u8], SaveError> {
        let len = self.read_u32()? as usize;
        if len > max_len {
            return Err(SaveError::InvalidData);
        }
        self.take(len)
    }

    #[cfg(test)]
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

pub fn encode_envelope(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + payload.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&SAVE_VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    let checksum = fnv1a_32(&out[4..]);
    out.extend_from_slice(&checksum.to_le_bytes());
    out
}

pub fn decode_envelope(raw: &[u8]) -> Result<(u16, &[u8]), SaveError> {
    if raw.len() < 14 {
        return Err(SaveError::UnexpectedEof);
    }
    if &raw[0..4] != MAGIC {
        return Err(SaveError::BadMagic);
    }
    let version = u16::from_le_bytes([raw[4], raw[5]]);
    if !(1..=SAVE_VERSION).contains(&version) {
        return Err(SaveError::UnsupportedVersion(version));
    }
    let payload_len = u32::from_le_bytes([raw[6], raw[7], raw[8], raw[9]]) as usize;
    let expected_total = 10usize
        .checked_add(payload_len)
        .and_then(|v| v.checked_add(4))
        .ok_or(SaveError::InvalidData)?;
    if raw.len() != expected_total {
        return Err(SaveError::UnexpectedEof);
    }
    let stored_crc = u32::from_le_bytes([
        raw[10 + payload_len],
        raw[11 + payload_len],
        raw[12 + payload_len],
        raw[13 + payload_len],
    ]);
    let actual_crc = fnv1a_32(&raw[4..10 + payload_len]);
    if stored_crc != actual_crc {
        return Err(SaveError::ChecksumMismatch);
    }
    Ok((version, &raw[10..10 + payload_len]))
}

pub fn default_save_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("FloatPlay").join("state.bin"))
}

pub fn custom_puzzle_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|p| PathBuf::from(p).join("FloatPlay").join("custom_puzzle.jpg"))
}

pub fn custom_puzzles_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("FloatPlay").join("puzzles.txt"))
}

pub fn save_atomic(path: &Path, payload: &[u8]) -> Result<(), SaveError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| SaveError::Io(e.to_string()))?;
    }
    let tmp = path.with_extension("tmp");
    let encoded = encode_envelope(payload);
    {
        let mut f = File::create(&tmp).map_err(|e| SaveError::Io(e.to_string()))?;
        f.write_all(&encoded)
            .map_err(|e| SaveError::Io(e.to_string()))?;
        f.sync_all().map_err(|e| SaveError::Io(e.to_string()))?;
    }
    fs::rename(&tmp, path).map_err(|e| SaveError::Io(e.to_string()))?;
    Ok(())
}

pub fn load_file(path: &Path) -> Result<(u16, Vec<u8>), SaveError> {
    let bytes = fs::read(path).map_err(|e| SaveError::Io(e.to_string()))?;
    let (ver, payload) = decode_envelope(&bytes)?;
    Ok((ver, payload.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_primitives_and_envelope() {
        let mut w = Writer::new();
        w.write_u8(7);
        w.write_bool(true);
        w.write_u16(512);
        w.write_i32(-42);
        w.write_u64(0xDEAD_BEEF_CAFE_BABE);
        w.write_f32(3.5);
        w.write_bytes(&[1, 2, 3, 4]);
        let bytes = encode_envelope(&w.into_bytes());

        let (ver, payload) = decode_envelope(&bytes).expect("valid envelope");
        assert_eq!(ver, SAVE_VERSION);
        let mut r = Reader::new(payload);
        assert_eq!(r.read_u8().unwrap(), 7);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_u16().unwrap(), 512);
        assert_eq!(r.read_i32().unwrap(), -42);
        assert_eq!(r.read_u64().unwrap(), 0xDEAD_BEEF_CAFE_BABE);
        assert!((r.read_f32().unwrap() - 3.5).abs() < 1e-6);
        assert_eq!(r.read_bytes(16).unwrap(), &[1, 2, 3, 4]);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn corrupt_and_bad_versions_fail_safely() {
        let encoded = encode_envelope(&[10, 20, 30, 40]);

        let mut bad_magic = encoded.clone();
        bad_magic[0] = b'X';
        assert_eq!(decode_envelope(&bad_magic), Err(SaveError::BadMagic));

        let mut future_ver = encoded.clone();
        future_ver[4] = 99;
        future_ver[5] = 0;
        assert_eq!(
            decode_envelope(&future_ver),
            Err(SaveError::UnsupportedVersion(99))
        );

        let mut flipped = encoded.clone();
        flipped[11] ^= 0xFF;
        assert_eq!(decode_envelope(&flipped), Err(SaveError::ChecksumMismatch));

        assert_eq!(
            decode_envelope(&encoded[..encoded.len() - 1]),
            Err(SaveError::UnexpectedEof)
        );
    }

    #[test]
    fn v1_envelope_decodes_cleanly() {
        let payload = [1u8, 2, 3, 4];
        let mut raw = Vec::new();
        raw.extend_from_slice(MAGIC);
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
        let crc = fnv1a_32(&raw[4..]);
        raw.extend_from_slice(&crc.to_le_bytes());
        let (ver, decoded) = decode_envelope(&raw).expect("v1 save should decode");
        assert_eq!(ver, 1);
        assert_eq!(decoded, &payload);
    }

    #[test]
    fn v2_envelope_decodes_cleanly() {
        let payload = [9u8, 8, 7, 6, 5];
        let mut raw = Vec::new();
        raw.extend_from_slice(MAGIC);
        raw.extend_from_slice(&2u16.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
        let crc = fnv1a_32(&raw[4..]);
        raw.extend_from_slice(&crc.to_le_bytes());
        let (ver, decoded) = decode_envelope(&raw).expect("v2 save should decode");
        assert_eq!(ver, 2);
        assert_eq!(decoded, &payload);
    }

    #[test]
    fn v3_envelope_decodes_cleanly() {
        let payload = [3u8, 4, 5, 6, 7, 8];
        let mut raw = Vec::new();
        raw.extend_from_slice(MAGIC);
        raw.extend_from_slice(&3u16.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
        let crc = fnv1a_32(&raw[4..]);
        raw.extend_from_slice(&crc.to_le_bytes());
        let (ver, decoded) = decode_envelope(&raw).expect("v3 save should decode");
        assert_eq!(ver, 3);
        assert_eq!(decoded, &payload);
    }

    #[test]
    fn v4_envelope_decodes_cleanly() {
        let payload = [4u8, 5, 6, 7, 8, 9];
        let mut raw = Vec::new();
        raw.extend_from_slice(MAGIC);
        raw.extend_from_slice(&4u16.to_le_bytes());
        raw.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        raw.extend_from_slice(&payload);
        let crc = fnv1a_32(&raw[4..]);
        raw.extend_from_slice(&crc.to_le_bytes());
        let (ver, decoded) = decode_envelope(&raw).expect("v4 save should decode");
        assert_eq!(ver, 4);
        assert_eq!(decoded, &payload);
    }
}
