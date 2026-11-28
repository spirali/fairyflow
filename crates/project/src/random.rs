//! Random identifiers from the operating system.

use fairyflow_core::SceneId;

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the operating system provides random bytes");
    bytes
}

/// A new random scene ID, such as `k3v9q2xa`.
pub fn new_scene_id() -> SceneId {
    let text: String = random_bytes::<8>()
        .iter()
        .map(|b| ALPHABET[usize::from(b & 31)] as char)
        .collect();
    SceneId::parse(&text).expect("the alphabet is valid for scene IDs")
}

/// A new 256-bit secret, as lowercase hexadecimal.
pub fn new_secret() -> String {
    random_bytes::<32>()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
