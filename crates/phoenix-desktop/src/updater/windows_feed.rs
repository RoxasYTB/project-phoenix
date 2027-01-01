use super::*;

// Only builds explicitly configured at compile time follow a Windows release feed.
pub(super) fn feed() -> Option<(&'static str, u64)> {
    let repo = option_env!("PHOENIX_WINDOWS_REPO")?;
    let build = option_env!("PHOENIX_WINDOWS_BUILD")?.parse().ok()?;
    Some((repo, build))
}

pub(super) fn latest(body: &str, repo: &str, current: u64) -> Result<Option<ReleaseInfo>, String> {
    let releases: Vec<Value> = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let owner = repo.split_once('/').ok_or("invalid release repository")?.0;
    let mut best = current;
    let mut found = None;
    for release in releases {
        if release["draft"] != false || release["prerelease"] != false
            || release["author"]["login"].as_str().is_none_or(|s| !s.eq_ignore_ascii_case(owner))
        {
            continue;
        }
        let Some(tag) = release["tag_name"].as_str() else { continue };
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) {
            continue;
        }
        let base = format!("https://github.com/{repo}/releases/download/{tag}");
        let Some(assets) = release["assets"].as_array() else { continue };
        let sums = format!("{base}/SHA256SUMS.txt");
        if !assets.iter().any(|a| a["name"] == "SHA256SUMS.txt" && a["browser_download_url"] == sums) {
            continue;
        }
        for asset in assets {
            let Some(name) = asset["name"].as_str() else { continue };
            let Some(build) = name.strip_prefix("discord-phoenix-full-").and_then(|s| s.strip_suffix(".exe"))
                .and_then(|s| s.parse::<u64>().ok()) else { continue };
            let size = asset["size"].as_u64().unwrap_or(0);
            let url = format!("{base}/{name}");
            if build <= best || asset["browser_download_url"] != url || !(1..=512*1024*1024).contains(&size) {
                continue;
            }
            best = build;
            found = Some(ReleaseInfo {
                tag: tag.into(),
                name: release["name"].as_str().unwrap_or(tag).into(),
                body: release["body"].as_str().unwrap_or_default().into(),
                html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
                prerelease: false,
                published_at: release["published_at"].as_str().unwrap_or_default().into(),
                asset: Some(ReleaseAsset { name: name.into(), download_url: url, size }),
                sha256sums_url: Some(sums.clone()),
            });
        }
    }
    Ok(found)
}

// Stage on the same volume. Windows can rename a running executable but cannot
// overwrite it. Keep the original available until the replacement is in place.
fn replace(exe: &Path, staged: &Path) -> std::io::Result<()> {
    let old = staged.with_extension("previous");
    std::fs::rename(exe, &old)?;
    if let Err(e) = std::fs::rename(staged, exe) {
        std::fs::rename(&old, exe)?;
        return Err(e);
    }
    Ok(())
}

pub(super) fn install(staged: &Path) -> Result<PathBuf, String> {
    use std::io::{Read, Seek, SeekFrom};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut file = std::fs::File::open(staged).map_err(|e| e.to_string())?;
    let mut header = [0u8; 64];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    let offset = u32::from_le_bytes(header[60..64].try_into().unwrap());
    let mut signature = [0u8; 6];
    file.seek(SeekFrom::Start(offset.into())).and_then(|_| file.read_exact(&mut signature)).map_err(|e| e.to_string())?;
    if !header.starts_with(b"MZ") || &signature != b"PE\0\0\x64\x86" {
        return Err("Expected a Windows x64 executable".into());
    }
    drop(file);
    replace(&exe, staged).map_err(|e| format!("Could not replace Phoenix: {e}"))?;
    Ok(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_owner_releases_with_matching_assets() {
        let base = "https://github.com/test/app/releases/download/test-2";
        let r = serde_json::json!({"tag_name":"test-2","draft":false,"prerelease":false,"author":{"login":"test"},
            "assets":[{"name":"discord-phoenix-full-20.exe","size":100,"browser_download_url":format!("{base}/discord-phoenix-full-20.exe")},
            {"name":"SHA256SUMS.txt","browser_download_url":format!("{base}/SHA256SUMS.txt")}]});
        let check = |v: &Value, n| latest(&format!("[{v}]"), "test/app", n).unwrap().is_some();
        assert!(check(&r, 19));
        assert!(!check(&r, 20));
        assert!(!check(&r, 21));
        for (pointer, value) in [("/draft", Value::Bool(true)), ("/prerelease", Value::Bool(true)),
            ("/author/login", "bot".into()), ("/assets/0/browser_download_url","https://example.com".into()),
            ("/assets/1/name","missing".into())] {
            let mut bad = r.clone();
            *bad.pointer_mut(pointer).unwrap() = value;
            assert!(!check(&bad, 1));
        }
    }

    #[test]
    fn replace_running_copy() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        let next = dir.path().join("next.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        std::fs::copy(&exe, &next).unwrap();
        let mut child = std::process::Command::new(&exe)
            .args(["--exact", "updater::windows_feed::tests::wait_in_copy", "--ignored"])
            .current_dir(dir.path()).spawn().unwrap();
        let result = replace(&exe, &next);
        let _ = child.wait();
        result.unwrap();
        assert!(exe.is_file());
    }

    #[test]
    #[ignore = "child process for replacement test"]
    fn wait_in_copy() {
        std::thread::sleep(Duration::from_millis(400));
    }

    #[test]
    fn replacement_restores_old_file_on_failure() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        let next = dir.path().join("next.exe");
        std::fs::write(&exe, b"original").unwrap();
        assert!(replace(&exe, &next).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"original");
        std::fs::write(&next, b"new").unwrap();
        replace(&exe, &next).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
    }
}
