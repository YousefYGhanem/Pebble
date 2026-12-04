// Signs Pebble Native installers. Used by the release workflow and by hand.
//
//   pebble-sign keygen <dir>               writes signing.key (secret, hex) and update-key.pub (public, hex)
//   pebble-sign sign <file>                signs with the hex secret key in $PEBBLE_NATIVE_SIGNING_KEY, writes <file>.sig
//   pebble-sign verify <file> <pubkey-file>
//
// The secret key is never printed.
use ed25519_dalek::{Signer, SigningKey};
use pebble_update::{hex_decode, hex_encode, parse_key_file, verify};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["keygen", dir] => keygen(Path::new(dir)),
        ["sign", file] => sign(Path::new(file)),
        ["verify", file, key] => verify_file(Path::new(file), Path::new(key)),
        _ => Err("usage: pebble-sign keygen <dir> | sign <file> | verify <file> <pubkey-file>".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pebble-sign: {e}");
            ExitCode::FAILURE
        }
    }
}

type Res = Result<(), String>;

fn keygen(dir: &Path) -> Res {
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| e.to_string())?;
    let key = SigningKey::from_bytes(&secret);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("signing.key"), hex_encode(&key.to_bytes())).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("update-key.pub"), hex_encode(key.verifying_key().as_bytes())).map_err(|e| e.to_string())?;
    println!("wrote signing.key (keep it secret) and update-key.pub in {}", dir.display());
    Ok(())
}

fn signing_key(hex: &str) -> Result<SigningKey, String> {
    let bytes: [u8; 32] = hex_decode(hex.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or("PEBBLE_NATIVE_SIGNING_KEY is not 64 hex characters")?;
    Ok(SigningKey::from_bytes(&bytes))
}

fn sign(file: &Path) -> Res {
    let hex = std::env::var("PEBBLE_NATIVE_SIGNING_KEY").map_err(|_| "PEBBLE_NATIVE_SIGNING_KEY is not set")?;
    let key = signing_key(&hex)?;
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let sig = key.sign(&data);
    let mut out = file.as_os_str().to_owned();
    out.push(".sig");
    std::fs::write(&out, hex_encode(&sig.to_bytes())).map_err(|e| e.to_string())?;
    println!("signed {}", file.display());
    Ok(())
}

fn verify_file(file: &Path, key_file: &Path) -> Res {
    let key = parse_key_file(&std::fs::read_to_string(key_file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut sig_path = file.as_os_str().to_owned();
    sig_path.push(".sig");
    let sig = std::fs::read_to_string(&sig_path).map_err(|e| format!("{}: {e}", Path::new(&sig_path).display()))?;
    verify(&data, &sig, &key).map_err(|e| e.to_string())?;
    println!("signature is valid");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_a_malformed_secret_key() {
        assert!(signing_key("zz").is_err());
        assert!(signing_key(&"ab".repeat(31)).is_err());
        assert!(signing_key(&format!(" {} \n", "ab".repeat(32))).is_ok());
    }

    #[test]
    fn keygen_sign_verify_round_trip() {
        let dir = std::env::temp_dir().join(format!("pebble-sign-test-{}", std::process::id()));
        keygen(&dir).unwrap();
        let file = dir.join("a.exe");
        std::fs::write(&file, b"installer bytes").unwrap();
        // set_var is unsafe in edition 2024; call the pieces directly instead
        let key = signing_key(&std::fs::read_to_string(dir.join("signing.key")).unwrap()).unwrap();
        std::fs::write(dir.join("a.exe.sig"), hex_encode(&key.sign(b"installer bytes").to_bytes())).unwrap();
        verify_file(&file, &dir.join("update-key.pub")).unwrap();
        std::fs::write(&file, b"tampered").unwrap();
        assert!(verify_file(&file, &dir.join("update-key.pub")).is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
