//! Chunk large mission snapshots below Beacon's frame limit. Keep at most
//! one bounded partial transfer per group. A new transfer starts at zero.
use crate::Refusal;
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub(super) const CHUNK: usize = 96 * 1024;
const MAX: usize = 64 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Part {
    digest: String,
    offset: usize,
    size: usize,
    data: String,
}

impl Part {
    pub fn split(bytes: &[u8]) -> impl Iterator<Item = Part> + '_ {
        let digest = format!("{:x}", Sha256::digest(bytes));
        bytes.chunks(CHUNK).enumerate().map(move |(n, chunk)| Part {
            digest: digest.clone(),
            offset: n * CHUNK,
            size: bytes.len(),
            data: STANDARD.encode(chunk),
        })
    }
}

#[derive(Default)]
pub(super) struct Incoming {
    peer: String,
    digest: String,
    size: usize,
    data: Vec<u8>,
}

impl Incoming {
    pub(super) fn accept(&mut self, peer: &str, p: Part) -> Result<Option<Vec<u8>>> {
        ensure!(
            p.offset < p.size && p.size <= MAX && p.digest.len() == 64,
            Refusal("INVALID_ARGUMENT")
        );
        let bytes = STANDARD
            .decode(p.data)
            .map_err(|_| Refusal("INVALID_ARGUMENT"))?;
        ensure!(
            bytes.len() == (p.size - p.offset).min(CHUNK),
            Refusal("INVALID_ARGUMENT")
        );
        if p.offset == 0 {
            *self = Self {
                peer: peer.to_owned(),
                digest: p.digest.clone(),
                size: p.size,
                data: Vec::new(),
            };
        }
        ensure!(
            self.peer == peer
                && self.digest == p.digest
                && self.size == p.size
                && self.data.len() == p.offset,
            Refusal("CONFLICT")
        );
        self.data.extend_from_slice(&bytes);
        if self.data.len() != self.size {
            return Ok(None);
        }
        let data = std::mem::take(self).data;
        ensure!(
            format!("{:x}", Sha256::digest(&data)) == p.digest,
            Refusal("INTEGRITY")
        );
        Ok(Some(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_cross_peer_out_of_order_and_corrupted_parts() -> Result<()> {
        let data = vec![123; CHUNK * 3 + 1];
        let mut incoming = Incoming::default();
        let split = || Part::split(&data).collect::<Vec<_>>();
        assert!(incoming.accept("a", split().remove(1)).is_err());
        assert!(incoming.accept("a", split().remove(0))?.is_none());
        assert!(incoming.accept("b", split().remove(1)).is_err());
        let mut tampered = split();
        tampered[3].data = STANDARD.encode([1]);
        for p in tampered.drain(..3) {
            assert!(incoming.accept("a", p)?.is_none());
        }
        assert!(incoming.accept("a", tampered.remove(0)).is_err());
        let mut result = None;
        for p in split() {
            result = incoming.accept("b", p)?;
        }
        assert_eq!(result, Some(data));
        Ok(())
    }
}
