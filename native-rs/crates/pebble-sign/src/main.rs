// Signs Pebble Native installers. Used by the release workflow and by hand.
//
//   pebble-sign keygen <dir>               writes signing.key (secret, hex) and update-key.pub (public, hex)
//   pebble-sign sign <file> <version>      signs with the hex secret key in $PEBBLE_NATIVE_SIGNING_KEY: writes
//                                          <file>.sig2 (version + SHA-256) and <file>.sig (the bytes, for copies
//                                          from before 0.7.1)
//   pebble-sign verify <file> <version> <pubkey-file>
//
// The secret key is never printed.
use ed25519_dalek::{Signer, SigningKey};
use pebble_update::{PRODUCT, hex_decode, hex_encode, parse_key_file, release_message, verify};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["keygen", dir] => keygen(Path::new(dir)),
        ["sign", file, version] => sign(Path::new(file), version),
        ["verify", file, version, key] => verify_file(Path::new(file), version, Path::new(key)),
        _ => Err("usage: pebble-sign keygen <dir> | sign <file> <version> | verify <file> <version> <pubkey-file>".into()),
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

fn with_ext(file: &Path, ext: &str) -> std::ffi::OsString {
    let mut out = file.as_os_str().to_owned();
    out.push(ext);
    out
}

fn sign(file: &Path, version: &str) -> Res {
    let hex = std::env::var("PEBBLE_NATIVE_SIGNING_KEY").map_err(|_| "PEBBLE_NATIVE_SIGNING_KEY is not set")?;
    let key = signing_key(&hex)?;
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let sig2 = key.sign(&release_message(PRODUCT, version, &data));
    std::fs::write(with_ext(file, ".sig2"), hex_encode(&sig2.to_bytes())).map_err(|e| e.to_string())?;
    // shortcut: the old .sig is still written for copies from before 0.7.1; drop it a few releases after
    std::fs::write(with_ext(file, ".sig"), hex_encode(&key.sign(&data).to_bytes())).map_err(|e| e.to_string())?;
    println!("signed {}", file.display());
    Ok(())
}

fn verify_file(file: &Path, version: &str, key_file: &Path) -> Res {
    let key = parse_key_file(&std::fs::read_to_string(key_file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let data = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let read = |ext: &str| { let p = with_ext(file, ext); std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", Path::new(&p).display())) };
    verify(&release_message(PRODUCT, version, &data), &read(".sig2")?, &key).map_err(|e| format!(".sig2: {e}"))?;
    verify(&data, &read(".sig")?, &key).map_err(|e| format!(".sig: {e}"))?;
    println!("both signatures are valid for {version}");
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
        std::fs::write(dir.join("a.exe.sig2"), hex_encode(&key.sign(&release_message(PRODUCT, "1.2.3", b"installer bytes")).to_bytes())).unwrap();
        let public = dir.join("update-key.pub");
        verify_file(&file, "1.2.3", &public).unwrap();
        assert!(verify_file(&file, "1.2.4", &public).is_err(), "another version");
        std::fs::write(&file, b"tampered").unwrap();
        assert!(verify_file(&file, "1.2.3", &public).is_err());
        std::fs::remove_dir_all(dir).ok();
    }
}
