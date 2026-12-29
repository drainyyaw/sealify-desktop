use blowfish::cipher::generic_array::GenericArray;
use blowfish::cipher::{BlockDecryptMut, KeyIvInit};

type BlowfishCbcDec = cbc::Decryptor<blowfish::Blowfish>;
#[cfg(test)]
type BlowfishCbcEnc = cbc::Encryptor<blowfish::Blowfish>;

const BLOCK: usize = 2048;
const STRIPE: usize = 3;

pub fn decrypt(data: &[u8], key: &[u8]) -> crate::Result<Vec<u8>> {
    let cipher = BlowfishCbcDec::new_from_slices(key, &[0u8; 8])
        .map_err(|e| crate::Error::Decrypt(format!("key/iv: {e}")))?;
    let mut out = Vec::with_capacity(data.len());
    let total = data.len();
    let mut i = 0usize;
    let mut chunk_index = 0usize;
    while i < total {
        let end = (i + BLOCK).min(total);
        let chunk = &data[i..end];
        if chunk_index.is_multiple_of(STRIPE) && chunk.len() == BLOCK {
            let mut buf = chunk.to_vec();
            let mut c = cipher.clone();
            for block in buf.chunks_mut(8) {
                c.decrypt_block_mut(GenericArray::from_mut_slice(block));
            }
            out.extend_from_slice(&buf);
        } else {
            out.extend_from_slice(chunk);
        }
        i = end;
        chunk_index += 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripe_decryption_roundtrips() {
        let key = [0x11u8; 16];
        let plain: Vec<u8> = (0..5000).map(|i| (i % 251) as u8).collect();
        let enc = encrypt_for_test(&plain, &key);
        let dec = decrypt(&enc, &key).unwrap();
        assert_eq!(dec, plain);
    }

    fn encrypt_for_test(data: &[u8], key: &[u8]) -> Vec<u8> {
        use blowfish::cipher::BlockEncryptMut;
        let mut out = Vec::new();
        let mut i = 0;
        let mut chunk_index = 0usize;
        while i < data.len() {
            let end = (i + BLOCK).min(data.len());
            let chunk = &data[i..end];
            if chunk_index.is_multiple_of(STRIPE) && chunk.len() == BLOCK {
                let mut buf = chunk.to_vec();
                let mut c = BlowfishCbcEnc::new_from_slices(key, &[0u8; 8]).unwrap();
                for block in buf.chunks_mut(8) {
                    c.encrypt_block_mut(GenericArray::from_mut_slice(block));
                }
                out.extend_from_slice(&buf);
            } else {
                out.extend_from_slice(chunk);
            }
            i = end;
            chunk_index += 1;
        }
        out
    }
}
