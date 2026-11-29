//! Codec XOR simply-Fi (pur, sans I/O).
//!
//! - Lecture : corps HTTP hex -> octets -> XOR clé 16 octets répétée (ou JSON clair).
//! - Écriture : query claire -> XOR clé -> hex majuscule.

use anyhow::{anyhow, Result};

/// XOR par clé répétée (le chiffrement simply-Fi).
pub fn xor_cipher(data: &[u8], key: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return data.to_vec();
    }
    data.iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect()
}

/// Chaîne claire -> hex majuscule des octets XORés (trames d'écriture).
pub fn encrypt_hex(plaintext: &str, key: &[u8]) -> String {
    let pt = plaintext.as_bytes();
    hex_upper(&xor_cipher(pt, key))
}

fn hex_upper(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(
            char::from_digit((b >> 4) as u32, 16)
                .unwrap()
                .to_ascii_uppercase(),
        );
        s.push(
            char::from_digit((b & 0xF) as u32, 16)
                .unwrap()
                .to_ascii_uppercase(),
        );
    }
    s
}

/// Corps HTTP -> octets utiles : soit JSON clair, soit ligne hexadécimale
/// (nettoyage des \x00, espaces, retours ligne — cf. parse_hex_response_body de simplyfi.py).
pub fn parse_body_to_bytes(body: &str) -> Result<Vec<u8>> {
    let raw = body.trim_matches('\u{0}').trim();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    if (raw.starts_with('{') && raw.ends_with('}')) || (raw.starts_with('[') && raw.ends_with(']'))
    {
        return Ok(raw.as_bytes().to_vec());
    }
    let hex_line = raw
        .split_whitespace()
        .last()
        .unwrap_or("")
        .replace([' ', '\t'], "");
    let hex_line = if hex_line.len() % 2 == 1 {
        format!("0{hex_line}")
    } else {
        hex_line
    };
    let mut out = Vec::with_capacity(hex_line.len() / 2);
    let bytes = hex_line.as_bytes();
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char)
            .to_digit(16)
            .ok_or_else(|| anyhow!("hex invalide : {hex_line}"))? as u8;
        let lo = (pair[1] as char)
            .to_digit(16)
            .ok_or_else(|| anyhow!("hex invalide : {hex_line}"))? as u8;
        out.push(hi << 4 | lo);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Trame réelle sniffée (Craig_McGowan, forum HA #195) : Grill 60 min, clé gcnlckfilnhcilie.
    const PLAIN: &str = "Selettore=7&Program=8&TimeProgr=60&RecipeId=NULL&RecipeStep=0&StartStop=1";
    const HEX: &str = "34060209171F091B09535F45391E0602150203515B4D3200010B3811060B1B585153483E06080F1909270C5E2739252941310B0F0A1B033A180B185E594A3A1106111A3F170416545D";

    #[test]
    fn encrypt_matches_captured_frame() {
        let hex = encrypt_hex(PLAIN, b"gcnlckfilnhcilie");
        assert_eq!(hex, HEX);
    }

    #[test]
    fn roundtrip_with_zero_key() {
        // Notre four : clé "0000000000000000" -> XOR avec 0x30 par octet.
        let enc = encrypt_hex(PLAIN, b"0000000000000000");
        let raw = parse_body_to_bytes(&enc).unwrap();
        let dec = xor_cipher(&raw, b"0000000000000000");
        assert_eq!(String::from_utf8_lossy(&dec), PLAIN);
    }

    #[test]
    fn parse_body_plain_json() {
        let b = "{\"status\":1}\n";
        assert_eq!(parse_body_to_bytes(b).unwrap(), b"{\"status\":1}");
    }

    #[test]
    fn parse_body_hex_with_junk() {
        assert_eq!(
            parse_body_to_bytes("\u{0} 0A0A \n").unwrap(),
            vec![0x0A, 0x0A]
        );
    }

    #[test]
    fn odd_hex_padded() {
        assert_eq!(parse_body_to_bytes("A0A").unwrap(), vec![0x0A, 0x0A]);
    }
}
