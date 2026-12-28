//! Vendor tool: create signing keys and issue licenses.
//!
//! license-tool keygen <private-key-file>
//! license-tool issue <private-key-file> <license-id> <licensee> <professional|studio> <seats> [valid-days]
//!
//! Keep the private key file offline. `*.key` files are ignored by git.

use std::fs::OpenOptions;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use ed25519_dalek::SigningKey;
use licensing::{Edition, License, issue};

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("keygen") if args.len() == 2 => {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            writeln!(file, "{}", B64.encode(seed)).map_err(|e| e.to_string())?;
            let public = SigningKey::from_bytes(&seed).verifying_key();
            println!("public key (FLOORCONVERT_LICENSE_PUBLIC_KEY): {}", B64.encode(public.to_bytes()));
            Ok(())
        }
        Some("issue") if (6..=7).contains(&args.len()) => {
            let text = std::fs::read_to_string(&args[1]).map_err(|e| format!("{}: {e}", args[1]))?;
            let seed: [u8; 32] = B64
                .decode(text.trim())
                .ok()
                .and_then(|b| b.try_into().ok())
                .ok_or("the key file is not a private key")?;
            let edition = match args[4].as_str() {
                "professional" => Edition::Professional,
                "studio" => Edition::Studio,
                other => return Err(format!("unknown edition '{other}'")),
            };
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_secs();
            let days: Option<u64> =
                args.get(6).map(|d| d.parse().map_err(|_| "valid-days must be a number")).transpose()?;
            let license = License {
                license_id: args[2].clone(),
                licensee: args[3].clone(),
                edition,
                seats: args[5].parse().map_err(|_| "seats must be a number")?,
                issued: now,
                expires: days.map(|d| now + d * 86_400),
            };
            println!("{}", issue(&license, &SigningKey::from_bytes(&seed)));
            Ok(())
        }
        _ => Err("usage: license-tool keygen <file> | issue <file> <id> <licensee> <edition> <seats> [days]".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(message) = run(&args) {
        eprintln!("{message}");
        std::process::exit(1);
    }
}
