use super::*;

#[test]
fn destinations() {
    for (input, host, port) in [
        ("prod", "prod", None),
        (" dev@lab:2202 ", "dev@lab", Some(2202)),
        ("kim@[2001:db8::1]:22", "kim@2001:db8::1", Some(22)),
        ("::1", "::1", None),
    ] {
        assert_eq!(
            Destination::parse(input).unwrap(),
            Destination {
                host: host.to_owned(),
                port
            }
        );
    }
    for bad in [
        "-V",
        "",
        "*",
        "!lab",
        "lab:0",
        "lab:65536",
        "user@-host",
        "a\nb",
        "host/dir",
        "u@@host",
        "a:b:c",
    ] {
        assert!(Destination::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn includes_support_absolute_paths_and_the_home_token() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let base = home.join(".ssh");
    let config = base.join("config");
    std::fs::create_dir(&base)?;
    let extra = home.join("work machines");
    std::fs::write(&extra, "Host Work\nUser someone\n")?;
    std::fs::write(home.join("personal"), "Host Home\n")?;
    std::fs::write(
        &config,
        format!("Include \"{}\" %d/personal\n", extra.display()),
    )?;
    let mut aliases = Aliases::default();
    aliases.visit(&config, &base, home, 0);
    assert_eq!(aliases.names["work"].detail(), "someone@Work");
    assert_eq!(aliases.names["home"].alias, "Home");
    Ok(())
}

#[test]
fn aliases_are_literal_sorted_deduplicated_and_cycle_safe() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let base = home.join(".ssh");
    std::fs::create_dir_all(base.join("hosts d")).unwrap();
    std::fs::write(base.join("config"), "HOST=Dev dev !skip *.net a? # ignore\nInclude \"hosts d/*\"\nHost *\n  HostName internal\n").unwrap();
    std::fs::write(
        base.join("hosts d/one"),
        "include ~/.ssh/config\nhost ci qa\n  HostName example.org\n  User dev\n  Port 2222\nMatch all\n  User other",
    )
    .unwrap();
    let mut aliases = Aliases::default();
    aliases.visit(&base.join("config"), &base, home, 0);
    assert_eq!(aliases.names["dev"].detail(), "");
    assert_eq!(aliases.names["ci"].detail(), "dev@example.org:2222");
    assert_eq!(
        aliases
            .names
            .into_values()
            .map(|h| h.alias)
            .collect::<Vec<_>>(),
        ["ci", "Dev", "qa"]
    );
}

#[test]
fn names_a_tool_installed_are_not_offered_as_machines() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let base = home.join(".ssh");
    std::fs::create_dir(&base).unwrap();
    std::fs::write(
        base.join("config"),
        "Host .host machine/.host\n  ProxyCommand none\nHost studio\n",
    )
    .unwrap();
    let names: Vec<_> = discover_at(home, &home.join("nowhere"))
        .into_iter()
        .map(|h| h.alias)
        .collect();
    assert_eq!(names, ["studio"]);
}

#[test]
fn literal_routes_honor_overrides_and_keep_managed_routes_intact() -> Result<()> {
    use crate::remote::Transport;
    let temp = tempfile::tempdir()?;
    let base = temp.path().join(".ssh");
    std::fs::create_dir(&base)?;
    std::fs::write(
        base.join("config"),
        "Host studio\n  HostName internal.invalid\n  User sam\n  Port 2222\nHost gated\n  HostName private.invalid\n  ProxyJump office\n",
    )?;
    let hosts = discover_at(temp.path(), &temp.path().join("etc"));
    let entry = hosts.iter().find(|h| h.alias == "studio").unwrap();
    assert_eq!(
        entry.resolve(&Destination::parse("studio")?),
        Some(Destination::parse("sam@internal.invalid:2222")?)
    );
    assert_eq!(
        entry.resolve(&Destination::parse("lee@studio:2200")?),
        Some(Destination::parse("lee@internal.invalid:2200")?)
    );
    assert_eq!(
        Transport::choose("studio", false, &hosts),
        Transport::BuiltIn
    );
    for address in ["gated", "lee@gated:2200"] {
        assert_eq!(
            Transport::choose(address, false, &hosts),
            Transport::OpenSsh
        );
    }
    assert_eq!(
        Transport::choose("studio", true, &hosts),
        Transport::OpenSsh
    );
    Ok(())
}
