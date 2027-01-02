# Sali

A small Windows desktop companion: a liquid-glass pill at the top of the screen, or Sali
herself standing at the bottom. Either one opens a liquid-glass panel.

- **Monitor**: processor, graphics, memory, disks, network, the temperature where the PC shares it, and the apps that use the most memory. **Boost memory**
  makes background apps give back memory they aren't using, without closing them. You
  can ask an app to close from here.
- **Tools**: clean caches, find big files, uninstall apps, choose what starts with Windows, test
  your internet, see what you copied, focus with a timer, and read a weekly report.
- **Claude**: chat with Claude about this PC. Claude can look things up, set
  reminders, change the sound and brightness, and open apps. It cleans, closes an app, looks at
  your screen or turns off the PC only after you press Allow.
- **People**: encrypted chat and file sharing with others on your network who use Sali, with one
  person, several, or everyone.
- **Notes**: write things down, and be reminded once, every day or every week.

## Install it

Download the setup from the [newest release](https://github.com/smbhathiya/project_sali/releases/latest)
and run it. It works on 64-bit Windows 10 and 11, needs nothing
else, and doesn't ask for administrator rights. Uninstalling asks whether to
delete your notes, chats and settings.

The setup isn't signed, so Windows may warn about an unknown publisher. Press **More info**, then
**Run anyway**.

## Update it

Sali asks GitHub for a new version when she starts and every six hours, and tells you when there
is one. A card below the pill has the
button too. **Update now** downloads the setup, compares it with GitHub's checksum and installs it. She
closes for a moment and comes back, and your notes, chats and settings stay. **Check now** is in
Settings. Nothing is installed until you press the button.

GitHub sees your internet address when Sali asks, as with any website, and nothing else about you.
Set `SALI_NO_UPDATE_CHECK=1` to stop her from looking by herself.

## Run it from the source

You need Windows 10 or 11 and [Rust](https://rustup.rs).

```powershell
cargo run --release
```

The app is then also at `target\release\sali.exe`.

Click the pill, Sali or the tray icon to open the panel. Click anywhere else to hide it. Drag the companion or any empty part
of the panel to move it. Drop the panel beside the companion and they join again. The tray
menu shows or hides the companion and the panel separately, and has Quit.

The first time, Sali asks for your name and gives you an icon with your initials. You can choose
another colour, a symbol or a photo, then or later in Settings. Others see your name and icon only
while chat is on.

**Settings** also shows a picture of each companion to choose from: Nova (the pill),
Sali or Molly. You can switch between Light, Dark
and Same as Windows there too. Each one comes to her own name: "Hey Nova", "Hey Sali" or "Hey Molly".

Pick a girl up and drop her, and she falls. Lower her gently to the floor and let go, and she bows
instead. Sali giggles at some touches of the mouse, and drinks coffee now and then.
After four minutes without you she lies down on the ground and sleeps under a blanket, until you point at her or talk to her.

While a girl is on the screen, **Her size** in Settings makes her smaller or bigger, from 60% to
160%. Her feet stay where they are.

## Notes, reminders and notifications

Write a note in the Notes tab and choose when to be reminded, or **No** for a plain note. A
reminder pops up and stays until you press **Done** or **In 10 minutes**.

- Reminders, messages, warnings and updates appear below Nova, or as a speech bubble of the
  girl you chose. If none of them is on the screen, or the panel is open beside a girl, they are in the top right
  corner. While the panel hangs below Nova, only reminders come there; the rest waits.
- Reminders need Sali to be running. One that was missed shows the next time you start her.
- New messages from people, nearly full memory or disks, a low battery and a processor that is
  busy for long pop up too, with a button that helps, such as **Boost now**. Settings turns these
  and the sound off.
- Nothing pops up while the screen is locked, or filled by a game or a presentation. It waits.
- Notes are saved in `%LOCALAPPDATA%\Sali\notes.dat`, encrypted for your Windows account.
  Claude can add a note or a reminder, and reads your open notes when you ask about them.
- While the focus timer runs, everything except reminders waits.
- Sali also tells you when the internet is gone for more than ten seconds, and when it is back.

## Connect Claude

The Claude tab uses Anthropic's official Claude Code and its own sign-in. Sali never sees your login.

1. Open the Claude tab and press **Install**. Sali runs Anthropic's
   [own installer](https://code.claude.com/docs/en/setup), which downloads over 300 MB. If you have
   Claude Code already, this step doesn't appear.
2. Press **Sign in**.

You need a paid Claude plan or an Anthropic Console account. If the CLI is somewhere unusual,
set `SALI_CLAUDE` to the full path of `claude.exe`.

If you want to give Sali to other people, check Anthropic's terms first: other apps may not
offer Claude sign-in as their own feature or handle login tokens, and products that run Claude Code
need to follow its [terms for products](https://code.claude.com/docs/en/legal-and-compliance).

## Talk to Sali

Press the microphone in the Claude tab and speak. The words appear in the box, so you can correct
them before you press **Send**. Sali reads the answer aloud when you asked by voice. To hear every
answer, turn on **Read every answer aloud** in Settings.

The pill has a microphone too. Press it and ask: your words appear below it while you speak, and
when you pause, Sali sends the question herself.
Her answer appears below the pill while she reads it aloud. Press the microphone again to send
sooner, or to ask something else. After an answer she listens for the next question for a few
seconds, so you can go on without pressing it. Say "stop" or "thank you" to end. You can turn this
off in Settings.

The microphone buttons only show while a microphone is connected.

Say what you need, for example "remind me to call Nimal at half past three", "turn the volume down",
"open Chrome" or "what does this error on my screen mean".

**The speech files.** The first time you press the microphone, Sali asks to download the speech
recognition for the language you choose: English (190 MB), Sinhala, or both (about 450 MB), and the
natural voice (157 MB). The recognition is
[whisper.cpp](https://github.com/ggml-org/whisper.cpp) with its *small* model for English, and
[a small model trained for Sinhala](https://huggingface.co/ceylonailabs/whisper-small-sinhala-ggml)
by Ceylon AI Labs (Apache 2.0). With **Both**, Sali notices which one you speak. Each file is checked
before it is used. All of it runs on your PC: Sali gives it the sound straight from memory and
saves none of it. Each PC needs its own download.

The models stay loaded in a second `sali.exe` while you talk, so nothing has to start first. It ends
after 3 minutes without work, and its memory is free again.

**Her voice.** [Supertonic 3](https://huggingface.co/Supertone/supertonic-3) (OpenRAIL-M) speaks on
your PC through [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache 2.0). Choose one of five
voices in Settings, under Voice, or go back to the voice of Windows. Neither speaks Sinhala, so a
Sinhala answer is shown but not spoken.

Without the files, Sali
uses the recognition that comes with Windows, which is much weaker and knows no Sinhala.

**Hey Sali, Hey Molly, Hey Nova.** Turn this on in Settings, under Voice, and say the name of the one
you chose, such as "Hey Nova, what time is it?", while you see
the pill or the girl. Light runs out from the pill, or the girl waves, and you can go on speaking at
once. The microphone is then on all the time, and a thin ring around it says so. The sound stays on
this PC and is forgotten at once. It needs the English files, and keeps them in memory.

Otherwise the microphone turns off when you press **Done** or **Send**, close the panel, or say
nothing for 12 seconds. Claude gets the text you send, like any other message.

## Start with Windows

An installed Sali adds herself to the apps that start with Windows, once. Turn it off in Settings,
under Companion, or in the Task Manager, and it stays off.

## The tools

- **Clean** clears a fixed list of caches.
- **Big files** lists files of 100 MB or more in your user folder, not those of apps. A file you
  delete goes to the Recycle Bin.
- **Uninstall** shows each app's size and, where Windows knows it, when you last used it. It starts
  the app's own uninstaller.
- **Startup apps** works like the list in the Task Manager. Entries for all users need an
  administrator, so Sali only shows them.
- **Speed test** uses Cloudflare's servers, only when you press the button, and up to 450 MB.
- **Clipboard** is off until you turn it on. It keeps the last 30 texts in memory until Sali closes.
  What password managers mark as private is left out. A password copied from elsewhere is not.
- **Focus timer** holds back what Sali has to say. It doesn't silence other apps.
- **Weekly report** sums up the last 7 days. The numbers are saved in
  `%LOCALAPPDATA%\Sali\week.dat`, encrypted for your Windows account.

## Chat with people on your network

Open the People tab on each PC and press **Turn on**. People appear by themselves. Chat is off until you turn it on. If Windows asks about network access, allow
private networks. Guest Wi-Fi often keeps PCs apart, and then nobody appears.

- Messages go straight from PC to PC, encrypted with the Noise protocol. A message to everyone
  is encrypted separately for each person who is online.
- Others on the network can see that a PC runs Sali, but not your name or messages.
- Chats are saved in `%LOCALAPPDATA%\Sali\chats.dat`, encrypted for your Windows account. The
  newest 500 messages of each chat are kept.
- Anyone can choose any name. To be sure who you are talking to, open **Safety** in a chat and
  compare the numbers in person or on a call.
- Messages to someone offline aren't delivered later by themselves. Press **Send again**.
- The switch beside your name makes you **Online** or **Offline**. Offline, others see you as
  offline within seconds, and nothing is sent or received, not even files that were on their way.
  You can still read your chats. Your choice stays after a restart.
- The same switch is at the top of every chat.
- The search box looks through names and messages.
- The bin in a chat clears its messages, or deletes the whole chat with the person. Your PC forgets
  them, and theirs keeps its copy. They are listed again when they are online. To keep somebody
  away, block them under **Safety**.
- People who are offline are listed only if you have messages with them, compared their safety code
  or blocked them. Somebody who installs Sali again is a new person, and the old one disappears.
- If a firewall keeps others from connecting to a PC, that PC keeps a connection open to each of them,
  so replies still arrive. Both need version 0.11.0 or newer. If both PCs refuse connections, allow
  Sali on one of them under Windows Security > Firewall & network protection > Allow an app.
- Claude has no access to these chats.

## Voice messages, pictures and copied text

The microphone in a chat records a voice message of up to 3 minutes. It is sent as a file, with a
**Play** button for the other person once they accept it. The paper clip also adds a picture of your
screen, without Sali on it, or puts the text you copied into the box. Nothing goes out until you press **Send**.
Recordings and pictures you send stay in `%LOCALAPPDATA%\Sali\outgoing`, not encrypted, for about a week.

## Send files

- **To one person or to everyone:** open the chat and press the paper clip and then **Files**, or drop files on the
  panel. Then press **Send**.
- **To several people:** press **Send files** under the list of people, and tick who should get them.

Each person sees the file's name and size, and nothing is saved on their PC until they press
**Accept**. Files go into `Downloads\Sali`. Up to 20 files go at once. Zip a folder before you
send it.

- Files use the same encrypted connections as messages. Only the people you sent a file to can
  fetch it, and **Stop sharing** ends that.
- Keep Sali running, and keep the file where it is, until everybody has it. If you change the file,
  send it again.
- A transfer that stops, for example because Wi-Fi drops, goes on where it was with **Continue**.
- Several people can fetch at the same time. They share the speed of your network.
- A received file never replaces another one and is never opened by itself. Windows treats it like
  a download from the internet, and Sali points out files that can change the PC, such as programs.

## What keeps your files safe

- Cleaning only touches a fixed list of cache folders. It never follows links, and it keeps
  files in shared folders that are less than a day old.
- A browser's cache can't be cleaned while that browser is running.
- Deleted cache files can't be restored, so the app asks before it deletes.
- **Automatic clean-up** in Settings is off until you turn it on. Then Sali doesn't ask: when memory
  has been over 80% full for 20 seconds, background apps give back what they aren't using, at most
  every 30 minutes. Once a day, while the PC is calm, plugged in and not filled by a game, she
  deletes temporary files and crash reports older than 7 days. Browser and graphics caches stay,
  because pages and games are slower without them.
- Claude gets six fixed tools and nothing else: no command line and no access to your files.
  The app itself waits for your Allow before it cleans or closes anything, and no answer
  within two minutes counts as Deny.
- Closing an app asks it politely, so it can still offer to save. Windows' own processes are
  protected.

## Change how Sali looks

Her pictures are in `assets`: `stand.png`, `sit.png`, `back.png` (720 x 1080, transparent
background). Replace them and rebuild. The app icon is `pill.png` (256 x 256), and the same picture as
`icon.ico` for Windows and the setup. If her face is
in a different place, update the positions in `Art::layout` in `src/ui/person.rs`, which are
measured on a 1024 x 1536 version of the picture. Her moves are in `src/ui/acting.rs`.

## Make a release

GitHub builds and publishes Sali. You need the [GitHub CLI](https://cli.github.com), signed in with
`gh auth login`. Write what is new in `release-notes.md`, commit your work, and run this in CMD or
PowerShell, in the project folder:

```bat
.\release 0.5.0
```

This raises the version and build number, pushes them, and shows the progress. GitHub runs the
tests, builds the app and its setup, and publishes the release. Every installed Sali then offers the
update. If a test fails, nothing is published.

To only test and build what is pushed, without publishing:

```bat
.\release test
```

To build the setup on your own PC, run `powershell -ExecutionPolicy Bypass -File .\build-setup.ps1`.
It needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) and puts the setup in `dist`. Builds made
any other way are called "test build".

## Test

```powershell
cargo test
```

One more test talks to the real Claude CLI. It uses your plan, and always answers Deny:

```powershell
cargo test live_chat -- --ignored
```

This measures file transfer inside one PC, without the network. It writes about 2.5 GB of temporary
files and removes them:

```powershell
cargo test --release file_speed -- --ignored --nocapture
```
