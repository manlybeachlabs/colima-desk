//! Sign a feed file for the release job (REL-005): `cargo run -p desk_update --example feed_sign -- <seed-file> <releases.linux-stable.json>`
//! writes `<releases.linux-stable.json>.sig`. The seed file holds the 32-byte Ed25519 seed as base64 (one line). `--public <seed-file>` prints
//! the public key for `FEED_PUBLIC_KEY_BASE64`.

use base64::{engine::general_purpose::STANDARD, Engine};
use desk_update::feed::{sign_feed, FeedKey};

fn seed(path: &str) -> [u8; 32] {
    let text = std::fs::read_to_string(path).expect("cannot read the seed file");
    STANDARD
        .decode(text.trim())
        .ok()
        .and_then(|raw| raw.try_into().ok())
        .expect("the seed file must hold 32 bytes as base64")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, seed_file] if flag == "--public" => {
            println!("{}", FeedKey::of_seed(&seed(seed_file)).to_base64())
        }
        [seed_file, feed] => {
            let bytes = std::fs::read(feed).expect("cannot read the feed file");
            std::fs::write(format!("{feed}.sig"), sign_feed(&seed(seed_file), &bytes))
                .expect("cannot write the signature");
        }
        _ => {
            eprintln!(
                "usage: feed_sign <seed-file> <feed.json>   |   feed_sign --public <seed-file>"
            );
            std::process::exit(2);
        }
    }
}
