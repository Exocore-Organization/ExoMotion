//! Desktop release staging only: never replace the running editor or invoke a package manager.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    process::{Command, Stdio},
};
const MAX: u64 = 256 * 1024 * 1024;
const REPO: &str = "https://github.com/Exocore-Organization/ExoMotion/releases/download";
const API: &str = "https://api.github.com/repos/Exocore-Organization/ExoMotion/releases/latest";
type R<T> = Result<T, Box<dyn std::error::Error>>;
fn read<const N: usize>(f: &mut impl Read) -> R<[u8; N]> {
    let mut b = [0; N];
    f.read_exact(&mut b)?;
    Ok(b)
}
fn hash(f: &mut File) -> R<(u64, String)> {
    f.seek(SeekFrom::Start(0))?;
    let mut buf = [0; 65536];
    let mut h = Sha256::new();
    let mut n = 0;
    loop {
        let got = f.read(&mut buf)?;
        if got == 0 {
            break;
        }
        n += got as u64;
        if n > MAX {
            return Err("Artifact too large".into());
        }
        h.update(&buf[..got]);
    }
    if n == 0 {
        return Err("Empty artifact".into());
    }
    f.seek(SeekFrom::Start(0))?;
    Ok((n, format!("{:x}", h.finalize())))
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn apply(
    base: &mut File,
    patch: &mut File,
    output: &mut File,
    old: &(u64, String),
    target: &(u64, String),
) -> R<()> {
    if &read::<8>(patch)? != b"EXODLT01"
        || u64::from_be_bytes(read(patch)?) != old.0
        || u64::from_be_bytes(read(patch)?) != target.0
        || hex(&read::<32>(patch)?) != old.1
        || hex(&read::<32>(patch)?) != target.1
    {
        return Err("Wrong delta endpoints".into());
    }
    let mut total = 0;
    let mut count = 0;
    let mut buf = [0; 65536];
    let mut digest = Sha256::new();
    loop {
        let op = read::<1>(patch)?[0];
        if op == 255 {
            if total != target.0 || patch.read(&mut buf[..1])? != 0 {
                return Err("Invalid patch terminator".into());
            }
            break;
        }
        count += 1;
        if count > 262144 || op > 1 {
            return Err("Invalid delta operation".into());
        }
        let off = if op == 0 {
            u64::from_be_bytes(read(patch)?)
        } else {
            0
        };
        let mut len = u32::from_be_bytes(read(patch)?) as u64;
        if len == 0 || len > target.0 - total || (op == 0 && (off > old.0 || len > old.0 - off)) {
            return Err("Delta span outside bounds".into());
        }
        total += len;
        let src: &mut dyn Read = if op == 0 {
            base.seek(SeekFrom::Start(off))?;
            &mut *base
        } else {
            &mut *patch
        };
        while len != 0 {
            let n = len.min(buf.len() as u64) as usize;
            src.read_exact(&mut buf[..n])?;
            output.write_all(&buf[..n])?;
            digest.update(&buf[..n]);
            len -= n as u64;
        }
    }
    if format!("{:x}", digest.finalize()) != target.1 {
        return Err("Reconstructed target checksum mismatch".into());
    }
    Ok(())
}
fn download(
    url: &str,
    limit: u64,
    dest: &mut impl Write,
    mut progress: impl FnMut(u64) -> R<()>,
) -> R<()> {
    let mut child = Command::new("curl")
        .args([
            "-q",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--location",
            "--max-redirs",
            "5",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "15",
            "--max-time",
            "600",
            "--max-filesize",
            &limit.to_string(),
            "--user-agent",
            "ExoMotion-Updater",
            url,
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdout.take().ok_or("Missing download pipe")?;
    let mut total = 0u64;
    let mut buf = [0; 65536];
    let result = (|| -> R<()> {
        loop {
            let n = pipe.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > limit {
                return Err("Exceeded download size".into());
            }
            dest.write_all(&buf[..n])?;
            progress(total)?;
        }
        Ok(())
    })();
    drop(pipe);
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err("Download failed".into());
    }
    Ok(())
}
fn asset(data: &Value, name: &str) -> R<Option<(u64, String)>> {
    let rows = data["assets"].as_array().ok_or("Missing release assets")?;
    let mut matches = rows.iter().filter(|a| a["name"] == name);
    let Some(row) = matches.next() else {
        return Ok(None);
    };
    if matches.next().is_some() || row["state"] != "uploaded" {
        return Err("Ambiguous/unavailable asset".into());
    }
    let len = row["size"]
        .as_u64()
        .filter(|v| *v > 0 && *v <= MAX)
        .ok_or("Invalid asset size")?;
    let sha = row["digest"]
        .as_str()
        .and_then(|v| v.strip_prefix("sha256:"))
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or("Missing official asset SHA-256")?;
    Ok(Some((len, sha.to_owned())))
}
pub(crate) fn file_name(kind: &str, version: &semver::Version) -> R<String> {
    Ok(match kind {
        "windows-x64" if cfg!(all(target_os = "windows", target_arch = "x86_64")) => {
            "ExoMotion.exe".into()
        }
        "linux-amd64" if cfg!(all(target_os = "linux", target_arch = "x86_64")) => {
            "exomotion-linux-amd64".into()
        }
        "linux-i386" if cfg!(all(target_os = "linux", target_arch = "x86")) => {
            "exomotion-linux-i386".into()
        }
        "deb-amd64" if cfg!(all(target_os = "linux", target_arch = "x86_64")) => {
            format!("exomotion_{version}-1_amd64.deb")
        }
        "deb-i386" if cfg!(all(target_os = "linux", target_arch = "x86")) => {
            format!("exomotion_{version}-1_i386.deb")
        }
        _ => return Err("Unsupported platform/architecture or package kind".into()),
    })
}
pub fn stage(kind: &str, base: &Path, output: &Path, full: bool) -> R<()> {
    stage_with(kind, base, output, full, None, |_, _, _, _| Ok(()))
}
pub(crate) fn stage_with(
    kind: &str,
    base: &Path,
    output: &Path,
    full: bool,
    approved: Option<(&semver::Version, Option<u64>)>,
    mut event: impl FnMut(&str, u64, u64, u64) -> R<()>,
) -> R<()> {
    if output.exists() {
        return Err("Output already exists; select a new filename".into());
    }
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    let mut body = Vec::new();
    download(API, 1024 * 1024, &mut body, |_| Ok(()))?;
    let release: Value = serde_json::from_slice(&body)?;
    if release["draft"] != false || release["prerelease"] != false {
        return Err("Refusing draft/prerelease".into());
    }
    let tag = release["tag_name"].as_str().ok_or("Missing release tag")?;
    let target = semver::Version::parse(tag.strip_prefix('v').ok_or("Invalid release version")?)?;
    if target <= current || !target.pre.is_empty() || !target.build.is_empty() {
        return Err("No newer stable release".into());
    }
    if let Some((v, _)) = approved {
        if v != &target {
            return Err("Release changed. Check again before downloading".into());
        }
    }
    let name = file_name(kind, &target)?;
    if output.file_name().and_then(|n| n.to_str()) != Some(name.as_str()) {
        return Err(format!("Output file must be named {name} in a new directory").into());
    }
    let expected = asset(&release, &name)?.ok_or("No matching official full asset")?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    event("planning", 0, expected.0, expected.0)?;
    if full {
        if let Some((_, Some(size))) = approved {
            if size != expected.0 {
                return Err("Full artifact size changed; check again".into());
            }
        }
        eprintln!("Full download explicitly requested: {} bytes", expected.0);
        event("full", 0, expected.0, expected.0)?;
        download(
            &format!("{REPO}/{tag}/{name}"),
            expected.0,
            staged.as_file_mut(),
            |n| event("full", n, expected.0, expected.0),
        )?;
    } else {
        let mut source = File::open(base).map_err(|_| {
            format!(
                "Exact old file unavailable. Full download {} bytes; rerun with --full to consent.",
                expected.0
            )
        })?;
        let old = hash(&mut source)?;
        let patch_name = format!("Desktop-{kind}-v{current}-to-{tag}-{}.exodelta", old.1);
        let patch_info=asset(&release,&patch_name)?.filter(|p|p.0<=expected.0*99/100).ok_or_else(||format!("No matching useful delta. Full download {} bytes; rerun with --full to consent.",expected.0))?;
        eprintln!(
            "Delta download {} bytes; full {} bytes ({} bytes saved)",
            patch_info.0,
            expected.0,
            expected.0 - patch_info.0
        );
        let mut patch = tempfile::tempfile()?;
        event("delta", 0, patch_info.0, expected.0)?;
        download(
            &format!("{REPO}/{tag}/{patch_name}"),
            patch_info.0,
            &mut patch,
            |n| event("delta", n, patch_info.0, expected.0),
        )?;
        event("verifying", patch_info.0, patch_info.0, expected.0)?;
        if hash(&mut patch)? != patch_info {
            return Err("Delta checksum/size mismatch; full download requires --full".into());
        }
        apply(
            &mut source,
            &mut patch,
            staged.as_file_mut(),
            &old,
            &expected,
        )?;
    }
    if hash(staged.as_file_mut())? != expected {
        return Err("Official target checksum/size mismatch".into());
    }
    #[cfg(unix)]
    if kind.starts_with("linux-") {
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o755))?;
    }
    staged.as_file().sync_all()?;
    staged.persist_noclobber(output)?;
    eprintln!("Verified update staged: {}. Close ExoMotion and install/run the staged official artifact yourself.",output.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_copy_literal_and_reject_trailing_bytes() {
        let mut old = tempfile::tempfile().unwrap();
        old.write_all(b"abcdef").unwrap();
        let old_info = hash(&mut old).unwrap();
        let new = b"cdeXYZ";
        let target = (new.len() as u64, format!("{:x}", Sha256::digest(new)));
        let mut patch = tempfile::tempfile().unwrap();
        patch.write_all(b"EXODLT01").unwrap();
        patch.write_all(&6u64.to_be_bytes()).unwrap();
        patch.write_all(&6u64.to_be_bytes()).unwrap();
        patch.write_all(&Sha256::digest(b"abcdef")).unwrap();
        patch.write_all(&Sha256::digest(new)).unwrap();
        patch.write_all(&[0]).unwrap();
        patch.write_all(&2u64.to_be_bytes()).unwrap();
        patch.write_all(&3u32.to_be_bytes()).unwrap();
        patch.write_all(&[1]).unwrap();
        patch.write_all(&3u32.to_be_bytes()).unwrap();
        patch.write_all(b"XYZ").unwrap();
        patch.write_all(&[255]).unwrap();
        patch.seek(SeekFrom::Start(0)).unwrap();
        let mut out = tempfile::tempfile().unwrap();
        apply(&mut old, &mut patch, &mut out, &old_info, &target).unwrap();
        assert_eq!(hash(&mut out).unwrap(), target);
        patch.seek(SeekFrom::End(0)).unwrap();
        patch.write_all(&[0]).unwrap();
        patch.seek(SeekFrom::Start(0)).unwrap();
        assert!(apply(
            &mut old,
            &mut patch,
            &mut tempfile::tempfile().unwrap(),
            &old_info,
            &target
        )
        .is_err());
    }
    #[test]
    fn official_asset_validation() {
        let rows = serde_json::json!({"assets":[{"name":"ExoMotion.exe","state":"uploaded","size":42,"digest":format!("sha256:{}","a".repeat(64))}]});
        assert_eq!(asset(&rows, "ExoMotion.exe").unwrap().unwrap().0, 42);
        assert!(asset(&rows, "missing").unwrap().is_none());
        let mut bad = rows.clone();
        bad["assets"][0]["digest"] = serde_json::json!("sha256:bad");
        assert!(asset(&bad, "ExoMotion.exe").is_err());
    }
}
