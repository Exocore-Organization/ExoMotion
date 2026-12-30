//! Release-side raw APK byte delta. Android applies the same documented wire
//! format using bounded file I/O; APKs are never unpacked or recompressed.
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    env,
    fs::{self, File, OpenOptions},
    io::{self, BufWriter, Write},
    path::Path,
};

const MAGIC: &[u8; 8] = b"EXODLT01";
const BLOCK: usize = 4096;
const BASE: u64 = 257;
const MAX_APK: u64 = 256 * 1024 * 1024;
const MAX_MATCHES: usize = 16;

fn read_bounded(path: &Path) -> io::Result<Vec<u8>> {
    let len = fs::metadata(path)?.len();
    if len == 0 || len > MAX_APK {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "APK size outside supported bounds",
        ));
    }
    let data = fs::read(path)?;
    if data.len() as u64 != len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "APK size changed while reading",
        ));
    }
    Ok(data)
}
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |h, &b| {
        h.wrapping_mul(BASE).wrapping_add(u64::from(b))
    })
}
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
fn literal(w: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    w.write_all(&[1])?;
    w.write_all(&(bytes.len() as u32).to_be_bytes())?;
    w.write_all(bytes)
}
fn copy(w: &mut impl Write, offset: usize, len: usize) -> io::Result<()> {
    w.write_all(&[0])?;
    w.write_all(&(offset as u64).to_be_bytes())?;
    w.write_all(&(len as u32).to_be_bytes())
}
fn generate(old: &[u8], new: &[u8], w: &mut impl Write) -> io::Result<(usize, usize)> {
    w.write_all(MAGIC)?;
    w.write_all(&(old.len() as u64).to_be_bytes())?;
    w.write_all(&(new.len() as u64).to_be_bytes())?;
    w.write_all(&digest(old))?;
    w.write_all(&digest(new))?;
    let mut chunks: HashMap<u64, Vec<usize>> = HashMap::new();
    for i in (0..old.len()).step_by(BLOCK) {
        if let Some(b) = old.get(i..i + BLOCK) {
            let offsets = chunks.entry(hash(b)).or_default();
            if offsets.len() < MAX_MATCHES {
                offsets.push(i);
            }
        }
    }
    let power = (0..BLOCK - 1).fold(1u64, |n, _| n.wrapping_mul(BASE));
    let mut pos = 0;
    let mut pending = 0;
    let mut copied = 0;
    let mut ops = 0;
    let mut h = new.get(..BLOCK).map(hash).unwrap_or(0);
    while pos + BLOCK <= new.len() {
        let mut best = None;
        if let Some(candidates) = chunks.get(&h) {
            for &offset in candidates {
                if old[offset..offset + BLOCK] != new[pos..pos + BLOCK] {
                    continue;
                }
                let mut len = BLOCK;
                let cap = (old.len() - offset).min(new.len() - pos);
                // Comparing 8-byte pieces rather than byte-by-byte in long
                // matching runs makes shifted APK entries inexpensive.
                while len + 8 <= cap
                    && old[offset + len..offset + len + 8] == new[pos + len..pos + len + 8]
                {
                    len += 8;
                }
                while len < cap && old[offset + len] == new[pos + len] {
                    len += 1;
                }
                if best.map_or(true, |(_, n)| len > n) {
                    best = Some((offset, len));
                }
                if len == cap && pos + len == new.len() {
                    break;
                }
            }
        }
        if let Some((mut offset, mut len)) = best {
            let end = pos + len;
            // Recover unaligned bytes before the first aligned matching block.
            while pos > pending && offset > 0 && old[offset - 1] == new[pos - 1] {
                pos -= 1;
                offset -= 1;
                len += 1;
            }
            if pending < pos {
                literal(w, &new[pending..pos])?;
                ops += 1;
            }
            copy(w, offset, len)?;
            copied += len;
            ops += 1;
            pos = end;
            pending = end;
            h = new.get(pos..pos + BLOCK).map(hash).unwrap_or(0);
        } else {
            if pos + BLOCK < new.len() {
                h = h
                    .wrapping_sub(u64::from(new[pos]).wrapping_mul(power))
                    .wrapping_mul(BASE)
                    .wrapping_add(u64::from(new[pos + BLOCK]));
            }
            pos += 1;
        }
    }
    if pending < new.len() {
        literal(w, &new[pending..])?;
        ops += 1;
    }
    w.write_all(&[255])?;
    Ok((copied, ops))
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("usage: exodelta OLD.apk NEW.apk OUTPUT.exodelta".into());
    }
    let old = read_bounded(Path::new(&args[0]))?;
    let new = read_bounded(Path::new(&args[1]))?;
    let path = Path::new(&args[2]);
    // Never overwrite existing release assets or either input.
    let f: File = OpenOptions::new().create_new(true).write(true).open(path)?;
    let result = (|| -> io::Result<(usize, usize)> {
        let mut w = BufWriter::new(f);
        let stats = generate(&old, &new, &mut w)?;
        w.flush()?;
        w.get_ref().sync_all()?;
        Ok(stats)
    })();
    match result {
        Ok((copied, ops)) => {
            let size = fs::metadata(path)?.len();
            eprintln!(
                "{} bytes → {} delta bytes; {} copied; {} operations",
                new.len(),
                size,
                copied,
                ops
            );
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(path);
            Err(e.into())
        }
    }
}
fn main() {
    if let Err(e) = run() {
        eprintln!("exodelta: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shifted_raw_bytes_reuse_the_base() {
        let old: Vec<u8> = (0..100_000).map(|i| (i * 37 + i / 251) as u8).collect();
        let mut new = vec![89; 177];
        new.extend_from_slice(&old[123..]);
        new.extend_from_slice(b"changed tail");
        let mut patch = vec![];
        let (copied, _) = generate(&old, &new, &mut patch).unwrap();
        assert!(copied > 95_000);
        assert!(patch.len() < 1000);
        assert_eq!(&patch[..8], MAGIC);
    }
    #[test]
    fn small_inputs_literal_only() {
        let mut p = vec![];
        assert_eq!(generate(b"old", b"new", &mut p).unwrap(), (0, 1));
        assert_eq!(&p[88..], &[1, 0, 0, 0, 3, b'n', b'e', b'w', 255]);
    }
}
