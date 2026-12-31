//! The updater against a made-up GitHub, and once against the real one.
use snipt::update::{REPO, UpdateResult, fetch, sha256, update};

/// snipt-tests.exe update folder port: tests/update_test.py runs a pretend GitHub on that port and a copy of Snipt in that folder.
pub fn update_test(folder: &str, port: &str) -> i32 {
    let (folder, port) = (folder.to_string(), port.to_string());
    // on a fresh thread, the way the updater runs
    std::thread::spawn(move || {
        let mut bad = 0;
        let host = format!("http://127.0.0.1:{port}");
        let (downloads, exe) = (format!("{host}/download/"), format!("{folder}\\snipt.exe"));
        let cases: [(&[&str], &str, UpdateResult); 18] = [
            (&["/none"], "1.0.0", UpdateResult::Latest),          // nothing published yet
            (&["/same"], "99.99.99", UpdateResult::Latest),       // already on it, however many digits its number has
            (&["/older"], "9.9.9", UpdateResult::Latest),         // never backwards
            (&["/broken"], "1.0.0", UpdateResult::Refused),       // not a release description at all
            (&["/elsewhere"], "1.0.0", UpdateResult::Refused),    // a download from another address
            (&["/nodigest"], "1.0.0", UpdateResult::Refused),     // no fingerprint to check it by
            (&["/tampered"], "1.0.0", UpdateResult::Refused),     // the file is not what the fingerprint says
            (&["/notsnipt"], "1.0.0", UpdateResult::Refused),     // the right fingerprint, but not Snipt
            (&["/wrongversion"], "1.0.0", UpdateResult::Refused), // Snipt, but not the version it claims
            (&["/cutoff"], "1.0.0", UpdateResult::Unreachable),   // the line drops half way
            (&["/good"], "1.0.0", UpdateResult::Ready),
            (&["/capitals"], "1.0.0", UpdateResult::Ready), // the project's name in other capitals is still the project
            (&["/none", "/test"], "1.0.0", UpdateResult::Ready), // "Test versions" is on, and there is one
            (&["/older", "/test"], "1.0.0", UpdateResult::Ready),
            (&["/good", "/oldtest"], "1.0.0", UpdateResult::Ready), // the full release is the newer one
            (&["/none", "/oldtest"], "9.9.9", UpdateResult::Latest),
            (&["/good", "/none"], "1.0.0", UpdateResult::Ready), // no test version right now
            (&["/none", "/tampered"], "1.0.0", UpdateResult::Refused), // checked just as strictly
        ];
        for (pages, current, expect) in cases {
            let full: Vec<String> = pages.iter().map(|page| format!("{host}{page}")).collect();
            let got = update(&full, &downloads, &exe, current).0;
            bad += (got != expect) as i32;
            println!("{} {:<14} {}", if got == expect { "ok    " } else { "FAILED" }, pages.concat(), got as i32);
        }
        let dead = update(&["http://127.0.0.1:1/x".to_string()], &downloads, &exe, "1.0.0").0; // no internet
        bad += (dead != UpdateResult::Unreachable) as i32;
        println!("{} offline        {}", if dead == UpdateResult::Unreachable { "ok    " } else { "FAILED" }, dead as i32);
        bad
    })
    .join()
    .unwrap_or(1)
}

/// snipt-tests.exe github: the same code against the real GitHub. Reads one public release, checks one tiny file of it against
/// its published fingerprint, and asks about Snipt's own releases. Nothing is saved.
pub fn github_test() -> i32 {
    std::thread::spawn(|| {
        let mut bad = 0;
        let (status, body) = fetch("https://api.github.com/repos/BurntSushi/ripgrep/releases/latest", 4 << 20);
        let page = String::from_utf8_lossy(&body).to_string();
        println!("release page: HTTP {status}, {} bytes", body.len());
        // the smallest file there is a .sha256 of about a hundred bytes
        let found = (|| {
            let name = page.find("windows-msvc.zip.sha256\"")?;
            let start = page[..name].rfind("{\"url\"")?;
            let digest = start + page[start..].find("\"digest\":\"sha256:")? + 17;
            let link = start + page[start..].find("\"browser_download_url\":\"")? + 24;
            Some((page.get(digest..digest + 64)?.to_string(), page[link..].split('"').next()?.to_string()))
        })();
        if let Some((print, url)) = found {
            let (status, body) = fetch(&url, 1 << 20); // github.com sends this on to another server
            let same = sha256(&body) == print;
            println!("download: HTTP {status}, {} bytes, fingerprint {}", body.len(), if same { "matches" } else { "DIFFERS" });
            bad += (status != 200 || !same) as i32;
        } else {
            println!("could not find the file to check");
            bad += 1;
        }
        println!("https://github.com/{REPO} releases: HTTP {} (404 means none yet)", fetch(&format!("https://api.github.com/repos/{REPO}/releases/latest"), 4 << 20).0);
        bad
    })
    .join()
    .unwrap_or(1)
}
