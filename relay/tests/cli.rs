use std::{env, fs, process::Command};

// No user settings, network discovery or real server are read by these tests.
fn cli(args: &[&str], env_key: Option<&str>, ok: bool) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_linkloom-relay"));
    cmd.env_remove("LINKLOOM_RELAY_SECRET");
    if let Some(k) = env_key {
        cmd.env("LINKLOOM_RELAY_SECRET", k);
    }
    let result = cmd.args(args).arg("--json").output().unwrap();
    assert_eq!(result.status.success(), ok);
    assert!(result.stderr.is_empty());
    let body = String::from_utf8(result.stdout).unwrap();
    assert_eq!(body.lines().count(), 1);
    assert!(body.contains(if ok { r#""ok":true"# } else { r#""ok":false"# }));
    if let Some(k) = env_key {
        assert!(!body.contains(k));
    }
    body
}

#[test]
fn local_config_check_no_overwrite_and_no_secret_leaks() {
    let secret = linkloom_relay::generate_secret().unwrap();
    let path = env::temp_dir().join(format!(
        "linkloom-test-{}.conf",
        linkloom_relay::generate_secret().unwrap()
    ));
    let file = path.to_str().unwrap();
    let init = ["init", "--config", file, "--max-pairs", "7"];
    assert!(cli(&init, Some(&secret), true).contains("127.0.0.1:47831"));
    assert!(cli(&init, None, false).contains("config_exists"));
    let cfg = fs::read_to_string(&path).unwrap();
    assert!(!cfg.contains(&secret) && cfg.contains("max_pairs=7"));
    let check = ["check", "--config", file, "--require-secret"];
    assert!(cli(&check, None, false).contains("invalid_secret"));
    assert!(cli(&check, Some(&secret), true).contains(r#""secret_ready":true"#));
    fs::write(
        &path,
        "bind=127.0.0.1:47831\nbind=127.0.0.1:47831\nmax_pairs=7",
    )
    .unwrap();
    assert!(cli(&check, Some(&secret), false).contains("invalid_config"));
    fs::write(&path, "bind=0.0.0.0:47831\nmax_pairs=7").unwrap();
    // With no key, even a regression in opt-in could not expose a listener.
    assert!(cli(&["serve", "--config", file], None, false).contains("remote_opt_in_required"));
    fs::remove_file(path).unwrap();
}

#[test]
fn cli_rejects_unrecognized_flags_and_out_of_range_values() {
    for args in [
        &["keygen"][..],
        &["help", "--unknown"],
        &["init", "--max-pairs", "65"],
        &["init", "--bind", "0.0.0.0:0"],
        &["init", "--max-pairs", "0"],
    ] {
        cli(args, None, false);
    }
}

#[test]
fn help_and_local_probe_in_json() {
    assert!(cli(&["help"], None, true).contains("LLR2"));
    assert!(cli(&["selftest"], None, true).contains("loopback"));
}
