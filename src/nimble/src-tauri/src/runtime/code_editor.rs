//! Opening the configuration in an editor: Visual Studio Code when it is
//! installed, otherwise the system's own text editor.

use std::path::{Path, PathBuf};

use super::action::Platform;
use super::config;
use super::executor::Launcher;

/// The folders Visual Studio Code is looked for in. Each is a field so a
/// test can point them at a folder of its own.
pub struct Machine {
    /// Where macOS apps are installed.
    pub applications: Vec<PathBuf>,
    /// Where Windows programs are installed, one folder above `Microsoft VS Code`.
    pub programs: Vec<PathBuf>,
    /// Where Linux commands are found: `PATH`, plus the places Visual Studio
    /// Code's package, Snap and Flatpak put it.
    pub commands: Vec<PathBuf>,
}

impl Machine {
    /// This computer's folders.
    pub fn here() -> Self {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        let home = config::home_folder();
        let under_home = |path: &str| home.as_ref().map(|home| home.join(path));
        let programs = [
            var("LOCALAPPDATA").map(|folder| folder.join("Programs")),
            var("ProgramFiles"),
            var("ProgramFiles(x86)"),
        ];
        let mut commands: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        commands.extend(
            [
                "/usr/bin",
                "/usr/local/bin",
                "/snap/bin",
                "/var/lib/flatpak/exports/bin",
            ]
            .map(PathBuf::from),
        );
        commands.extend(under_home(".local/share/flatpak/exports/bin"));
        Self {
            applications: ["/Applications"]
                .map(PathBuf::from)
                .into_iter()
                .chain(under_home("Applications"))
                .collect(),
            programs: programs.into_iter().flatten().collect(),
            commands,
        }
    }
}

/// How to start an installed Visual Studio Code.
#[derive(Debug, PartialEq, Eq)]
pub struct Vscode {
    program: String,
    /// What comes before the file or folder to open.
    leading: Vec<String>,
}

impl Vscode {
    fn open(&self, target: &Path, launcher: &dyn Launcher) -> Result<(), String> {
        let mut args = self.leading.clone();
        args.push(target.to_string_lossy().into_owned());
        launcher.spawn_detached(&self.program, &args)
    }
}

/// Visual Studio Code on this computer, if it is installed.
pub fn vscode(platform: Platform, machine: &Machine) -> Option<Vscode> {
    let found = |folders: &[PathBuf], names: &[PathBuf]| {
        folders
            .iter()
            .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
            .find(|path| path.exists())
    };
    let path = |path: PathBuf| path.to_string_lossy().into_owned();
    match platform {
        Platform::Macos => {
            found(&machine.applications, &["Visual Studio Code.app".into()]).map(|app| Vscode {
                program: "open".into(),
                leading: vec!["-a".into(), path(app)],
            })
        }
        Platform::Windows => found(
            &machine.programs,
            &[Path::new("Microsoft VS Code").join("Code.exe")],
        )
        .map(|exe| Vscode {
            program: path(exe),
            leading: Vec::new(),
        }),
        Platform::Linux => found(
            &machine.commands,
            &["code".into(), "com.visualstudio.code".into()],
        )
        .map(|command| Vscode {
            program: path(command),
            leading: Vec::new(),
        }),
    }
}

/// The program and arguments that open `path` in the system's text editor.
pub fn system_editor(platform: Platform, path: &str) -> (String, Vec<String>) {
    match platform {
        Platform::Macos => ("open".into(), vec!["-t".into(), path.into()]),
        Platform::Windows => ("notepad.exe".into(), vec![path.into()]),
        Platform::Linux => ("xdg-open".into(), vec![path.into()]),
    }
}

/// Opens `file` in Visual Studio Code if it is installed and starts, and
/// otherwise in the system's text editor.
pub fn open_file(
    file: &Path,
    platform: Platform,
    launcher: &dyn Launcher,
    machine: &Machine,
) -> Result<(), String> {
    if let Some(code) = vscode(platform, machine)
        && code.open(file, launcher).is_ok()
    {
        return Ok(());
    }
    let (program, args) = system_editor(platform, &file.to_string_lossy());
    launcher
        .spawn_detached(&program, &args)
        .map_err(|e| format!("The file could not be opened. {e}"))
}

/// Opens `folder` in Visual Studio Code, creating it first so a folder
/// nothing was saved in yet can still be opened.
pub fn open_folder(
    folder: &Path,
    platform: Platform,
    launcher: &dyn Launcher,
    machine: &Machine,
) -> Result<(), String> {
    let code = vscode(platform, machine).ok_or("Visual Studio Code is not installed.")?;
    std::fs::create_dir_all(folder).map_err(|e| format!("The folder could not be created. {e}"))?;
    code.open(folder, launcher)
        .map_err(|e| format!("The folder could not be opened in Visual Studio Code. {e}"))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Recorder {
        calls: Mutex<Vec<(String, Vec<String>)>>,
        /// Programs that fail to start.
        failing: Vec<String>,
    }

    impl Launcher for Recorder {
        fn spawn_detached(&self, program: &str, args: &[String]) -> Result<(), String> {
            self.calls
                .lock()
                .unwrap()
                .push((program.to_owned(), args.to_vec()));
            if self.failing.iter().any(|failing| failing == program) {
                Err(format!("{program}: not started"))
            } else {
                Ok(())
            }
        }
    }

    fn empty() -> Machine {
        Machine {
            applications: Vec::new(),
            programs: Vec::new(),
            commands: Vec::new(),
        }
    }

    #[test]
    fn this_computers_folders_are_found() {
        let machine = Machine::here();
        assert!(
            machine
                .applications
                .contains(&PathBuf::from("/Applications"))
        );
        assert!(machine.commands.contains(&PathBuf::from("/usr/bin")));
    }

    #[test]
    fn it_is_found_where_each_platform_installs_it() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("Visual Studio Code.app");
        std::fs::create_dir(&app).unwrap();
        let exe = root.path().join("Microsoft VS Code");
        std::fs::create_dir(&exe).unwrap();
        std::fs::write(exe.join("Code.exe"), "").unwrap();
        std::fs::write(root.path().join("code"), "").unwrap();
        let machine = Machine {
            applications: vec![root.path().into()],
            programs: vec![root.path().into()],
            commands: vec![root.path().into()],
        };
        assert_eq!(
            vscode(Platform::Macos, &machine),
            Some(Vscode {
                program: "open".into(),
                leading: vec!["-a".into(), app.to_string_lossy().into_owned()],
            })
        );
        assert_eq!(
            vscode(Platform::Windows, &machine).unwrap().program,
            exe.join("Code.exe").to_string_lossy()
        );
        assert_eq!(
            vscode(Platform::Linux, &machine).unwrap().program,
            root.path().join("code").to_string_lossy()
        );
        for platform in [Platform::Macos, Platform::Windows, Platform::Linux] {
            assert_eq!(vscode(platform, &empty()), None);
        }
    }

    #[test]
    fn a_file_opens_in_vscode_when_it_is_installed() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("code"), "").unwrap();
        let machine = Machine {
            commands: vec![root.path().into()],
            ..empty()
        };
        let launcher = Recorder::default();
        open_file(
            Path::new("/c/leaders.toml"),
            Platform::Linux,
            &launcher,
            &machine,
        )
        .unwrap();
        assert_eq!(
            launcher.calls.lock().unwrap().as_slice(),
            [(
                root.path().join("code").to_string_lossy().into_owned(),
                vec!["/c/leaders.toml".to_string()]
            )]
        );
    }

    #[test]
    fn a_file_opens_in_the_system_editor_without_vscode_or_when_it_fails() {
        let launcher = Recorder::default();
        open_file(Path::new("/c/a.toml"), Platform::Macos, &launcher, &empty()).unwrap();
        open_file(
            Path::new("C:\\a.toml"),
            Platform::Windows,
            &launcher,
            &empty(),
        )
        .unwrap();
        open_file(Path::new("/c/a.toml"), Platform::Linux, &launcher, &empty()).unwrap();
        let programs: Vec<_> = launcher
            .calls
            .lock()
            .unwrap()
            .iter()
            .map(|(program, _)| program.clone())
            .collect();
        assert_eq!(programs, ["open", "notepad.exe", "xdg-open"]);

        let root = tempfile::tempdir().unwrap();
        let code = root.path().join("code");
        std::fs::write(&code, "").unwrap();
        let machine = Machine {
            commands: vec![root.path().into()],
            ..empty()
        };
        let launcher = Recorder {
            failing: vec![code.to_string_lossy().into_owned()],
            ..Recorder::default()
        };
        open_file(Path::new("/c/a.toml"), Platform::Linux, &launcher, &machine).unwrap();
        let calls = launcher.calls.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1].0, "xdg-open");
        drop(calls);
        let broken = Recorder {
            failing: vec!["xdg-open".into()],
            ..Recorder::default()
        };
        let error =
            open_file(Path::new("/c/a.toml"), Platform::Linux, &broken, &empty()).unwrap_err();
        assert!(
            error.starts_with("The file could not be opened."),
            "{error}"
        );
    }

    #[test]
    fn the_folder_opens_in_vscode_and_is_created_first() {
        let root = tempfile::tempdir().unwrap();
        let code = root.path().join("code");
        std::fs::write(&code, "").unwrap();
        let machine = Machine {
            commands: vec![root.path().into()],
            ..empty()
        };
        let folder = root.path().join("not yet saved");
        let launcher = Recorder::default();
        open_folder(&folder, Platform::Linux, &launcher, &machine).unwrap();
        assert!(folder.is_dir());
        assert_eq!(
            launcher.calls.lock().unwrap().as_slice(),
            [(
                code.to_string_lossy().into_owned(),
                vec![folder.to_string_lossy().into_owned()]
            )]
        );
        let error = open_folder(&folder, Platform::Linux, &launcher, &empty()).unwrap_err();
        assert_eq!(error, "Visual Studio Code is not installed.");
        let broken = Recorder {
            failing: vec![code.to_string_lossy().into_owned()],
            ..Recorder::default()
        };
        let error = open_folder(&folder, Platform::Linux, &broken, &machine).unwrap_err();
        assert!(
            error.contains("could not be opened in Visual Studio Code"),
            "{error}"
        );
    }
}
