use anyhow::{Context, Result};
use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::path::Path;

thread_local! {
    static HASH_BUF: RefCell<Vec<u8>> = RefCell::new(vec![0u8; 1 << 20]);
}

pub fn hash_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut hasher = blake3::Hasher::new();
    HASH_BUF.with(|cell| -> Result<()> {
        let mut buf = cell.borrow_mut();
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(())
    })?;
    Ok(hasher.finalize().to_hex().to_string())
}
