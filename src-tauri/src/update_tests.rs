use super::*;

// Made once with `tauri signer`, over FILE as version 99.0.0. The private half was thrown away.
const KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEREQzYyOTE0MUZFQzFGRjAKUldUd0grd2ZGQ25HM2NxMlhpcEJHV0NETS9sQW9TK3FCUWVtUXIzam5nUjBGQjhkMWlSdFhLQXIK";
const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUd0grd2ZGQ25HM1R3V0tPbTlEeTZNNitMVGVTdTN4QmhaSm1zb1N6T3BONnMxNjFPWkN4TlJRdkMyRitmOVJUbnMzRmFoUTZDNkZmbzhhc3NzK3ZwMytyb1grWTB2RXdRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4Nzg4NTg2CWZpbGU6VC5leGUJdmVyc2lvbjo5OS4wLjAKdFIyRWdpQlNqUXdRY3FIbTY2MVFOVmN2OVY0dUIxVjhUYzk5T1drbWh4aElqdzdVNkJVVm11SG5wbWxBVk5WMlhpTzE4NDIyMUk5NStxUWhWNmNFQ1E9PQo=";
const FILE: &[u8] = b"pretend installer\n";

fn v(s: &str) -> Version {
    Version::parse(s).unwrap()
}
fn latest(version: &str, file: &str) -> Latest {
    Latest {
        version: v(version),
        file: file.into(),
        signature: SIGNATURE.into(),
    }
}
fn waiting() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    keep(d.path(), FILE, &latest("99.0.0", "x-setup.exe")).unwrap();
    d
}

#[test]
fn only_our_own_signature_over_this_file_and_version_counts() {
    assert!(genuine(KEY, FILE, SIGNATURE, &v("99.0.0")));
    assert!(!genuine(
        KEY,
        b"pretend installer!",
        SIGNATURE,
        &v("99.0.0")
    ));
    // a genuine old release, named as a newer one
    assert!(!genuine(KEY, FILE, SIGNATURE, &v("100.0.0")));
    assert!(!genuine(KEY, FILE, SIGNATURE, &v("99.0.0-beta")));
    for bad in ["", "not base64", "bm90IGEgc2lnbmF0dXJl"] {
        assert!(!genuine(KEY, FILE, bad, &v("99.0.0")), "{bad}");
        assert!(!genuine(bad, FILE, SIGNATURE, &v("99.0.0")), "{bad}");
    }
    // someone else's key
    let text = String::from_utf8(STANDARD.decode(KEY).unwrap()).unwrap();
    let other = STANDARD.encode(text.replace("3cq2", "3cq3"));
    assert!(!genuine(&other, FILE, SIGNATURE, &v("99.0.0")));
}

#[test]
fn the_list_can_only_name_a_file_of_our_own_releases() {
    let url = address(&latest("1.2.3", "Threadix_1.2.3_x64-setup.exe")).unwrap();
    assert!(url.starts_with("https://github.com/"));
    assert!(url.ends_with("/Threadix/releases/download/v1.2.3/Threadix_1.2.3_x64-setup.exe"));
    for bad in [
        "../../x/y-setup.exe",
        "a b-setup.exe",
        "x-setup.exe?a",
        "threadix.zip",
        "",
    ] {
        assert!(address(&latest("1.2.3", bad)).is_none(), "{bad}");
    }
}

#[test]
fn a_waiting_update_is_installed_at_the_next_start_and_tried_once() {
    let d = waiting();
    let old = v("0.2.0");
    assert_eq!(
        at_start(d.path(), KEY, &old),
        AtStart::Install(d.path().join("setup.exe"))
    );
    // still the old version: it starts as usual, and that version is not downloaded again
    assert_eq!(at_start(d.path(), KEY, &old), AtStart::Nothing);
    assert!(!d.path().join("setup.exe").exists());
    let p = pending(d.path()).unwrap();
    let new = latest("99.0.0", "x-setup.exe");
    assert!(matches!(
        next(&new, &old, true, Some(&p)),
        Next::ByHand(Some(_))
    ));
    let newer = latest("99.0.1", "x-setup.exe");
    assert_eq!(next(&newer, &old, true, Some(&p)), Next::Download);
}

#[test]
fn a_start_after_the_update_says_so_once_and_cleans_up() {
    let d = waiting();
    at_start(d.path(), KEY, &v("0.2.0"));
    assert_eq!(at_start(d.path(), KEY, &v("99.0.0")), AtStart::JustUpdated);
    assert!(!d.path().exists());
    assert_eq!(at_start(d.path(), KEY, &v("99.0.0")), AtStart::Nothing);
}

#[cfg(windows)]
#[test]
fn an_installer_that_is_still_running_is_cleaned_up_once_it_ends() {
    use std::os::windows::fs::OpenOptionsExt;
    let d = waiting();
    at_start(d.path(), KEY, &v("0.2.0"));
    // as Windows holds a running program: others may read it, not delete it
    let running = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(d.path().join("setup.exe"))
        .unwrap();
    assert_eq!(at_start(d.path(), KEY, &v("99.0.0")), AtStart::JustUpdated);
    assert!(d.path().join("setup.exe").exists());
    // said once, even if it is started again before the installer has ended
    assert_eq!(at_start(d.path(), KEY, &v("99.0.0")), AtStart::Nothing);
    clean_up_later(d.path().into());
    std::thread::sleep(std::time::Duration::from_millis(700));
    drop(running);
    for _ in 0..50 {
        if !d.path().exists() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("the installer was left behind");
}

#[test]
fn nothing_else_lying_there_is_ever_run() {
    let old = v("0.2.0");
    let swapped = waiting();
    fs::write(swapped.path().join("setup.exe"), b"something else").unwrap();
    assert_eq!(at_start(swapped.path(), KEY, &old), AtStart::Nothing);
    assert!(!swapped.path().exists());

    let half = waiting();
    fs::remove_file(half.path().join("update.json")).unwrap();
    assert_eq!(at_start(half.path(), KEY, &old), AtStart::Nothing);

    let gone = waiting();
    fs::remove_file(gone.path().join("setup.exe")).unwrap();
    assert_eq!(at_start(gone.path(), KEY, &old), AtStart::Nothing);

    // installed by hand in the meantime
    let past = waiting();
    assert_eq!(at_start(past.path(), KEY, &v("99.1.0")), AtStart::Nothing);
    assert!(!past.path().exists());
}

#[test]
fn what_to_do_about_the_newest_release() {
    let (new, old) = (latest("0.10.0", "x-setup.exe"), v("0.9.0"));
    assert_eq!(next(&new, &old, true, None), Next::Download);
    assert_eq!(next(&new, &old, false, None), Next::ByHand(None)); // portable
    assert_eq!(next(&new, &v("0.10.0"), true, None), Next::Current);
    assert_eq!(next(&new, &v("0.11.0"), true, None), Next::Current);
    // a test version gives way to the real one
    assert_eq!(next(&new, &v("0.10.0-beta.1"), true, None), Next::Download);
    let p = Pending {
        version: v("0.10.0"),
        signature: String::new(),
        tried: false,
    };
    assert_eq!(next(&new, &old, true, Some(&p)), Next::Ready);
}
