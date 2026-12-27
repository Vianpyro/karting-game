//! Lets Discord start the game, when an invitation is accepted while it is closed.

#[cfg(target_os = "linux")]
pub(crate) fn register(application: &str) -> std::io::Result<()> {
    use std::io::ErrorKind;

    let folders = directories::BaseDirs::new().ok_or(ErrorKind::NotFound)?;
    let program = std::env::current_exe()?;
    let program = program.to_str().ok_or(ErrorKind::InvalidData)?;
    let folder = folders.data_dir().join("applications");
    declare(application, program, &folder, "xdg-mime")
}

/// `chooser` makes the entry the one that opens the scheme.
#[cfg(target_os = "linux")]
fn declare(
    application: &str,
    program: &str,
    folder: &std::path::Path,
    chooser: &str,
) -> std::io::Result<()> {
    let name = format!("discord-{application}.desktop");
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join(&name), entry(application, program))?;
    let scheme = format!("x-scheme-handler/discord-{application}");
    let mut command = std::process::Command::new(chooser);
    let status = command.args(["default", &name, &scheme]).status()?;
    if !status.success() {
        return Err(std::io::Error::other(format!("{chooser}: {status}")));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn quote(program: &str) -> String {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "/._-+".contains(letter);
    if program.chars().all(plain) {
        // xdg-open finds no quoted program outside of the large desktops.
        return program.into();
    }
    let mut quoted = String::from('"');
    for letter in program.chars() {
        // A value is unescaped once as a text, then once more as a command.
        match letter {
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '`' | '$' => quoted.extend([r"\\", letter.encode_utf8(&mut [0; 4])]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(letter),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(target_os = "linux")]
fn entry(application: &str, program: &str) -> String {
    let program = quote(program);
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Grand Petit Prix\n\
         Exec={program} %u\n\
         NoDisplay=true\n\
         MimeType=x-scheme-handler/discord-{application};\n"
    )
}

#[cfg(windows)]
pub(crate) fn register(application: &str) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind};
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let program = std::env::current_exe()?;
    let program = program.to_str().ok_or(ErrorKind::InvalidData)?;
    let scheme = format!(r"HKCU\Software\Classes\discord-{application}");
    let command = format!(r"{scheme}\shell\open\command");
    let title = "URL:Grand Petit Prix";
    let start = format!("\"{program}\"");
    for value in [
        [&scheme, "/ve", "/d", title].as_slice(),
        &[&scheme, "/v", "URL Protocol", "/d", ""],
        &[&command, "/ve", "/d", &start],
    ] {
        let mut reg = std::process::Command::new("reg");
        reg.arg("add").args(value).arg("/f");
        let output = reg.creation_flags(CREATE_NO_WINDOW).output()?;
        if !output.status.success() {
            return Err(Error::other(format!("reg: {}", output.status)));
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    #[cfg(target_os = "linux")]
    #[test]
    fn a_path_is_quoted_for_the_desktop() {
        let entry = super::entry("12", r#"/my games/50%/$a"\karting"#);
        let command = r#"Exec="/my games/50%%/\\$a\\"\\\\karting" %u"#;
        assert!(entry.lines().any(|line| line == command), "{entry}");
        let plain = super::entry("12", "/opt/grand-petit-prix/grand-petit-prix");
        assert!(plain.contains("\nExec=/opt/grand-petit-prix/grand-petit-prix %u\n"));
        assert!(entry.contains("MimeType=x-scheme-handler/discord-12;\n"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_desktop_is_told_how_to_start_the_game() {
        let folder = std::env::temp_dir().join(format!("karting-launch-{}", std::process::id()));
        let declare = |chooser| super::declare("12", "/opt/karting", &folder, chooser);
        let (told, refused) = (declare("true"), declare("false"));
        let entry = std::fs::read_to_string(folder.join("discord-12.desktop"));
        std::fs::remove_dir_all(&folder).unwrap();
        told.unwrap();
        assert!(refused.is_err());
        assert_eq!(entry.unwrap(), super::entry("12", "/opt/karting"));
    }

    #[cfg(windows)]
    #[test]
    fn the_registry_knows_how_to_start_the_game() {
        super::register("test").unwrap();
        let reg = |args: &[&str]| {
            let mut reg = std::process::Command::new("reg");
            let output = reg.args(args).output().unwrap();
            assert!(output.status.success(), "{args:?}");
            String::from_utf8_lossy(&output.stdout).into_owned()
        };
        let scheme = r"HKCU\Software\Classes\discord-test";
        let command = format!(r"{scheme}\shell\open\command");
        let start = reg(&["query", &command, "/ve"]);
        let protocol = reg(&["query", scheme, "/v", "URL Protocol"]);
        reg(&["delete", scheme, "/f"]);
        let program = std::env::current_exe().unwrap();
        assert!(
            start.contains(&format!("\"{}\"", program.display())),
            "{start}"
        );
        assert!(protocol.contains("REG_SZ"), "{protocol}");
    }

    #[test]
    fn the_bundle_of_macos_declares_the_scheme() {
        let bundle = include_str!("../../../release/macos/Info.plist");
        let scheme = format!("<string>discord-{}</string>", crate::presence::APPLICATION);
        assert!(bundle.contains(&scheme));
    }
}
