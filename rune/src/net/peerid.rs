//! Peer IDs as discobox writes them (`pkg/endpoint/peerid.go`): the 32-byte ed25519 public key
//! in lowercase Crockford base32, four Luhn-checked groups, shown as `d1-xxxxxxx-…`.

const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const PREFIX: &str = "d1";
const DATA_SYMBOLS: usize = 52; // 256 key bits + 4 zero bits, five bits a symbol
const GROUP: usize = 13; // data symbols per Luhn group
const BODY: usize = DATA_SYMBOLS + DATA_SYMBOLS / GROUP; // 56 with the four checks

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PeerId(pub [u8; 32]);

impl std::fmt::Debug for PeerId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.display())
    }
}

fn value(c: u8) -> Option<u32> {
    ALPHABET.iter().position(|&a| a == c).map(|p| p as u32)
}

fn luhn(symbols: &[u8]) -> u8 {
    let mut factor = 2;
    let mut sum = 0;
    for &c in symbols.iter().rev() {
        let addend = value(c).unwrap_or(0) * factor;
        sum += addend / 32 + addend % 32;
        factor = if factor == 2 { 1 } else { 2 };
    }
    ALPHABET[((32 - sum % 32) % 32) as usize]
}

impl PeerId {
    /// The checked body without dashes: what discobox stores and compares (`d1` + 56 symbols).
    pub fn key(&self) -> String {
        let mut data = Vec::with_capacity(DATA_SYMBOLS);
        let mut acc: u32 = 0;
        let mut bits = 0;
        for &byte in self.0.iter() {
            acc = (acc << 8) | byte as u32;
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                data.push(ALPHABET[((acc >> bits) & 31) as usize]);
            }
        }
        data.push(ALPHABET[((acc << (5 - bits)) & 31) as usize]); // the last bit plus four zeros
        let mut out = String::from(PREFIX);
        for group in data.chunks(GROUP) {
            out.push_str(std::str::from_utf8(group).unwrap());
            out.push(luhn(group) as char);
        }
        out
    }

    /// The display form: `d1` and a dash before every seven symbols.
    pub fn display(&self) -> String {
        let key = self.key();
        let mut out = String::from(PREFIX);
        for chunk in key.as_bytes()[PREFIX.len()..].chunks(7) {
            out.push('-');
            out.push_str(std::str::from_utf8(chunk).unwrap());
        }
        out
    }

    /// `d1-` and the first seven symbols, for logs and tight spaces.
    pub fn short(&self) -> String {
        format!("{PREFIX}-{}", &self.key()[PREFIX.len()..PREFIX.len() + 7])
    }

    /// Parse a peer ID, forgiving dashes, case and the look-alikes i/l (1) and o (0).
    pub fn parse(text: &str) -> Result<PeerId, String> {
        let folded: String = text
            .trim()
            .chars()
            .filter(|c| *c != '-')
            .map(|c| match c.to_ascii_lowercase() {
                'i' | 'l' => '1',
                'o' => '0',
                c => c,
            })
            .collect();
        let body = folded.strip_prefix(PREFIX).ok_or_else(|| format!("a peer ID starts with {PREFIX}-"))?;
        let body = body.as_bytes();
        if body.len() != BODY {
            return Err(format!("a peer ID has {BODY} symbols after {PREFIX}-, this has {}", body.len()));
        }
        let mut data = Vec::with_capacity(DATA_SYMBOLS);
        for (g, group) in body.chunks(GROUP + 1).enumerate() {
            if let Some(bad) = group.iter().find(|c| value(**c).is_none()) {
                return Err(format!("{:?} is not a peer ID symbol", *bad as char));
            }
            if luhn(&group[..GROUP]) != group[GROUP] {
                return Err(format!("group {} of this peer ID fails its check; look for a mistyped symbol", g + 1));
            }
            data.extend_from_slice(&group[..GROUP]);
        }
        let mut bytes = [0u8; 32];
        let (mut acc, mut bits, mut n) = (0u32, 0, 0);
        for &c in &data {
            acc = (acc << 5) | value(c).unwrap();
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                if n < 32 {
                    bytes[n] = (acc >> bits) as u8;
                    n += 1;
                }
            }
            acc &= (1 << bits) - 1;
        }
        if acc != 0 {
            return Err("this peer ID's padding is not zero".into());
        }
        Ok(PeerId(bytes))
    }
}

/// The certificate a client presents on its first stream (`pkg/endpoint/peercert.go`): the
/// enrolled key vouches, for a day, for this process's own transport key.
pub fn peer_certificate(issuer: &ed25519_dalek::SigningKey, subject: &[u8; 32], now_unix: u64) -> [u8; 144] {
    use ed25519_dalek::Signer;
    let mut b = [0u8; 144];
    b[..7].copy_from_slice(b"DBXPEER");
    b[7] = 1;
    b[8..40].copy_from_slice(issuer.verifying_key().as_bytes());
    b[40..72].copy_from_slice(subject);
    b[72..80].copy_from_slice(&(now_unix + 24 * 60 * 60).to_be_bytes());
    let signature = issuer.sign(&b[..80]);
    b[80..].copy_from_slice(&signature.to_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";
    const HEX: &str = "6ebfa69c6f71c5f4948a0ac6eabe40ec5bc261cb799d61462e5aaf4421cee2ec";

    fn hex(s: &str) -> [u8; 32] {
        let mut b = [0u8; 32];
        for i in 0..32 {
            b[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap();
        }
        b
    }

    #[test]
    fn matches_discobox_test_vector() {
        assert_eq!(PeerId(hex(HEX)).display(), TEXT);
        assert_eq!(PeerId::parse(TEXT).unwrap(), PeerId(hex(HEX)));
        assert_eq!(PeerId([0; 32]).display(), "d1-0000000-0000000-0000000-0000000-0000000-0000000-0000000-0000000");
    }

    #[test]
    fn forgives_formatting_and_catches_typos() {
        let loose = TEXT.to_uppercase().replace('-', "").replace('0', "O");
        assert_eq!(PeerId::parse(&loose).unwrap(), PeerId(hex(HEX)));
        let typo = TEXT.replacen("dtztd73", "dtztd74", 1);
        assert!(PeerId::parse(&typo).is_err());
        assert!(PeerId::parse(HEX).is_err());
    }

    #[test]
    fn certificate_layout_verifies() {
        use ed25519_dalek::{Signature, Verifier};
        let issuer = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let cert = peer_certificate(&issuer, &[9; 32], 1_000);
        assert_eq!(&cert[..8], b"DBXPEER\x01");
        assert_eq!(u64::from_be_bytes(cert[72..80].try_into().unwrap()), 1_000 + 86_400);
        let sig = Signature::from_bytes(cert[80..].try_into().unwrap());
        issuer.verifying_key().verify(&cert[..80], &sig).unwrap();
    }
}
