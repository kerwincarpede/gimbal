# Workspace profiles

Use a workspace profile to open the applications, folders and links you need for a project and run its startup commands.

1. In **Workspace profiles**, choose **New profile** and give it a name.
2. Choose **Add item**, name the item, then use the platform tabs under **Targets** to configure where it opens. A single item can point to different targets on Windows, macOS and Linux. Select **Not available** on platforms where the item does not apply.
3. Choose **Save profile**. Use **Edit** to change the profile later or **Delete** to remove it.

Profiles use the configuration folder shown in **Settings**. They are included when you move the folder, import or export a configuration, or open the last good copy. If the folder or file changes while you edit a profile, Gimbal keeps the draft visible so you can copy any changes before reopening the latest version.

## Targets

| Type | What to enter |
| --- | --- |
| **Application** | The bundle ID on macOS, the full executable path or App User Model ID on Windows, or the desktop entry ID on Linux. |
| **Folder** | The path to a folder on that platform. |
| **URL** | A full URL. Gimbal passes it to the system handler, including `raycast://` links and their arguments. |
| **Command** | A program with arguments or a shell script, with an optional working folder and environment. Set a timeout and output limit. Review the command and choose **Trust this command** before running it. |

Gimbal flags profiles with invalid items. Use **Edit** to correct the item or remove it. Other valid profiles remain available.

Imported settings cannot grant command trust. Gimbal checks the exact command against the local trust store just before it runs. A change to the command needs fresh trust.

## Activation

Choose **Activate** on a saved profile. Gimbal processes its items in the order shown in the editor. Only one workspace activation can run at a time.

- Gimbal leaves an identifiable running app open and reports **Already running**. It checks macOS bundle IDs, Windows process executable paths and packaged app IDs, and Linux desktop-entry launch metadata and local D-Bus app ownership. Linux uses the same check on X11 and Wayland. Apps whose identity is missing or inaccessible go through the platform launcher.
- **Handed to the system** means the launch request was accepted. It can be too early to tell whether the app or resource finished opening.
- Items with no target on this platform and items that fail are reported individually. Gimbal continues through the remaining items and never retries a command on its own.
- **Cancel activation** lets the current item finish, skips the items still waiting and leaves anything already opened running. Choosing **Activate** again starts a new run and can run trusted commands again.

Activate profiles from the main window. Profiles open and reuse apps in the current desktop session.
