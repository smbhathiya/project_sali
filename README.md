# Sali

A small Windows desktop companion. She sits in the corner of the screen, stands up when she
is needed, and opens a panel that looks like her speech bubble.

- **Monitor**: processor, memory, disks, network and the apps that use the most memory. You
  can ask an app to close from here.
- **Clean**: measures and clears temporary files, browser caches, graphics caches and crash
  reports.
- **Claude**: chat with Claude about this PC. Claude can look things up, and can clean caches
  or close an app only after you press Allow.

## Run it

You need Windows 10 or 11 and [Rust](https://rustup.rs).

```powershell
cargo run --release
```

The app is then also at `target\release\sali.exe`.

Click Sali or the tray icon to open the panel, and right-click her to see a move. Drag her or
any empty part of the panel to move it. Drop the panel beside her and it becomes her speech
bubble again. The tray menu shows or hides Sali and the panel separately, and has Quit. **Theme**, in the panel and in the tray menu,
switches between Light, Dark and Same as Windows.

## Connect Claude

The Claude tab uses the official Claude CLI and its own sign-in. Sali never sees your login.

1. Install the CLI: `winget install Anthropic.ClaudeCode`
2. Open the Claude tab and press **Sign in**.

You need a paid Claude plan or an Anthropic Console account. If the CLI is somewhere unusual,
set `SALI_CLAUDE` to the full path of `claude.exe`.

If you want to give Sali to other people, check Anthropic's terms first: other apps may not
offer Claude sign-in as their own feature or handle login tokens.

## What keeps your files safe

- Cleaning only touches a fixed list of cache folders. It never follows links, and it keeps
  files in shared folders that are less than a day old.
- A browser's cache can't be cleaned while that browser is running.
- Deleted cache files can't be restored, so the app asks before it deletes.
- Claude gets six fixed tools and nothing else: no command line and no access to your files.
  The app itself waits for your Allow before it cleans or closes anything, and no answer
  within two minutes counts as Deny.
- Closing an app asks it politely, so it can still offer to save. Windows' own processes are
  protected.

## Change how Sali looks

Her pictures are in `assets`: `stand.png`, `sit.png`, `back.png` (720 x 1080, transparent
background) and `face.png` (the app icon, 256 x 256). Replace them and rebuild. If her face is
in a different place, update the positions in `Art::layout` in `src/ui/person.rs`, which are
measured on a 1024 x 1536 version of the picture. Her moves are in `src/ui/acting.rs`.

## Test

```powershell
cargo test
```

One more test talks to the real Claude CLI. It uses your plan, and always answers Deny:

```powershell
cargo test -- --ignored
```
