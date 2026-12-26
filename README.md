<img src="ui/logo.png" width="96" alt="">

# Nova

Operate your Windows PC by voice or from your phone, in Hindi, English or the mix of both.
Nova sees your screen and works in your apps, finds and opens your files, controls the PC and answers questions, and it
stays out of the way while you play.

## What you can say

| | Examples |
|---|---|
| Any app | "Notepad mein doodh, ande aur bread ki list likho", "Excel mein header row bold karo", "show me where to add a pivot table" |
| Files | "Resume wali PDF dhoondo", "sabse nayi screenshot kholo", "doosra wala kholo", "is file ka summary batao" |
| Apps | "Chrome kholo", "Notepad band karo", "Downloads folder kholo" |
| PC | "Volume 40 karo", "brightness kam karo", "screenshot lo", "PC lock karo", "battery kitni hai" |
| Music | "Koi accha gaana chala do", "agla gaana", "gaana roko" |
| Answers | "Aaj ka mausam kaisa hai?", "18% of 2400", or any question |
| Memory | "Yaad rakhna ki meri car ki service March mein hai", "tumhe kya kya yaad hai?" |

Nova keeps no to-dos, timers or reminders of its own. Ask for one and, with an AI key, it offers to add it in TaskPulse for you.

"Close …" works for any open program or folder window, also ones Nova did not open: it asks the window to close, so an app with unsaved work can still ask you. A website open in a browser tab is not closed this way.

With **Settings → General → Tell me when something needs me**, Nova speaks up when the battery falls to 20% and 10%, and when a download in your Downloads folder finishes. It stays quiet during a game.

Shutdown, restart and sleep always ask for a yes first. Programs and scripts found by a search are shown but never started.

## What Nova learns from you

Nova gets better the more you use it, and keeps what it learned on your PC. **Knowledge → What Nova has learned** lists all of it,
with a button to remove anything that is wrong.

- **What you teach it.** Say "always use the YouTube Music app, not the browser", "aage se reports Excel mein kholna" or
  "next time …", and it saves that and follows it in every later conversation. With an AI key it also saves corrections and
  preferences you mention in passing, without being asked. "Tumhe kya kya yaad hai?" lists them; "forget the one about …"
  removes one.
- **Installed apps first.** If a site such as YouTube Music is installed as an app, Nova opens and plays in the app, not in
  the browser.
- **Phrases it knows by heart.** When the AI had to work out what a phrase of yours means, such as which app, song or volume,
  and it meant the same thing twice, Nova remembers it and from then on does it at once, without calling the AI.
- **Screen tasks it can repeat.** When Nova finishes a task on the screen and the result was checked, it keeps the steps: which
  button, which field, which keys. Asked the same way again, it repeats them without sending the screen to the AI. Before every
  step it checks on the PC that the same button or field is really there, and it still asks before anything risky. If the
  screen looks different, it goes back to the AI, which gets the old steps as a hint and needs fewer rounds. Tasks where you
  had to help, or with something private on the screen, are not kept.
- **Routines.** One phrase for several commands: "jab main work mode bolun to chrome kholo aur volume 30 karo", or
  "when I say good night, mute and lock the pc". You can also add them on the Knowledge page. Each step must be a direct
  command Nova understands by itself; shutdown, restart and sleep cannot be part of a routine.

Say "no" or "galat" right after Nova used a learned phrase or screen task, and it drops it.

Commands Nova understands by itself, such as apps, volume, files, music and the time, never use the AI. It is called only for
open questions, for requests Nova has not met before and for work on the screen. The Knowledge page counts the AI calls of
today and how many requests were done without it. Nova does not change its own program; it learns your preferences, facts,
phrases and steps.

## Working on your screen

Ask for something in any app and Nova does it step by step: it looks at the window, clicks, types, scrolls and moves between apps.
Ask "kahan hai" or "show me how" and it circles the right place instead, and you do the clicking.

- A small panel at the top shows each step. Type or say a change at any time.
- It stops when you press **Esc**, press **Stop**, or take over with your mouse.
- It asks before it sends, posts, buys, deletes, installs or changes security settings.
- It never types or reads passwords, one-time codes or card numbers, and it cannot use windows that run as administrator.
- It needs a Gemini API key, or an Ollama model that supports tools.

**Settings → What Nova may do** sets each kind of action to allow, ask or block, and lists apps and folders Nova must stay out of.
Nova does not open, read or click in a blocked app, and takes no picture of the screen while one is visible.
Buying, installing, terminal commands and account changes can be blocked but never run unasked.

While it works, the text of the active window, and sometimes a picture of the screen, goes to Gemini. The first time, it asks for your permission.

## When Nova listens and talks

An animated star appears over your other apps while Nova listens, thinks or speaks, with the words below it. Its ring moves
with the sound of the voice. Clicks go through it, and it never appears during games. Switch it off in **Settings → Voice**.

### Only listen to my voice

Nova can ignore spoken commands from other people. In **Settings → Voice**, download the voice check files (30 MB), choose
**Teach Nova my voice** and say three full sentences. Then switch on **Only listen to my voice**. From then on each spoken
command is compared with your voice on this PC, and a command in a clearly different voice is dropped before Nova acts on it.
Typed commands and commands from your phone are not checked.

What it stores is a list of numbers that describes how your voice sounds, in `voiceprint.json` in the data folder. No recording
is kept and nothing is sent anywhere. **Forget my voice** deletes it.

Its limits:

- It is a convenience, not a lock. A recording of you, or someone who sounds much like you, can get through. Keep the
  guardrails on for anything that matters.
- When Nova is unsure, it accepts, so that your own commands are not refused. Very short phrases such as "Hey Nova" on their
  own say too little about a voice and are always accepted; the command that follows is checked.
- In tests with recordings of six voices, a different voice saying a full sentence was refused 117 times out of 135, and
  the owner was never refused. The ones let through were voices that sound alike. Noise and distance from the microphone
  make every voice harder to tell apart.
- Teach it again if you change the microphone or your voice is refused, for example with a cold.

## From your phone

The Android app talks to Nova over your own network, or from anywhere through Tailscale, so you can speak or type a command,
see the answer arrive, control volume and music, watch a screen task and stop it. It can also show the PC's screen live.

1. Copy `Nova-1.0.0.apk` to the phone and open it. Android asks to allow installing from that source.
2. On the PC: **Settings → Phone**, switch on phone access and press **Add a phone**. Windows asks for an administrator
   once, to let your own network reach Nova.
3. In the app, choose your PC. Both screens show a six-digit number. If they match, press **Yes, allow** on the PC.

That is needed once per phone. Remove a phone in the same place at any time; it is cut off at once.
The connection is encrypted, the app accepts only the PC it was paired with, and Nova answers only addresses on a local network
or on Tailscale. The PC must be on. The guardrails apply to what you ask Nova from the phone as well.

### Live screen

An approved phone can see the PC's screen live and use its mouse and keyboard. This is off at first: switch on
**Settings → Phone → Show my screen on my phone** on the PC. The switch appears once phone access is on.
Then press the screen button in the top bar of the app.

| | Trackpad mode | Touch mode |
|---|---|---|
| Click | Tap anywhere; the pointer stays where it is | Tap the exact spot |
| Move the pointer | Drag | It goes where you touch |
| Drag something | Tap, then drag | Drag |
| Right click | Hold, or tap with two fingers | The same |
| Scroll | Two fingers | The same |
| Zoom | Pinch | The same |

The keyboard has the special keys of a PC as well, and with several monitors you can switch between them.

- A bar at the top of the PC's screen shows which phone is viewing. **Stop** on it ends the viewing at once.
- The phone sees everything on the screen and you do the clicking, so the guardrails and blocked apps do not apply here.
- The PC must be on, awake and signed in. The lock screen and administrator permission prompts cannot be shown or controlled.
- Programs that run as administrator may ignore the phone's mouse and keyboard.

### Several PCs

Tap the PC's name in the top bar of the app to open **My PCs**. It shows which PCs are answering. Tap one to give it
commands, or the button beside it to open its screen. The app is connected to one PC at a time.

Every PC needs Nova with phone access on, and someone at that PC has to allow the phone once. **Add a PC** finds the ones
on the same network by itself. For a PC somewhere else, choose **Enter the address instead** and type its Tailscale address.

### From anywhere

1. Install [Tailscale](https://tailscale.com) on the PC and on the phone, and sign in with the same account on both.
2. Connect the phone to Nova once at home, on the same Wi-Fi. It learns the PC's Tailscale address then.

After that the app switches by itself when you leave home, as long as Tailscale is on at both ends. It uses the same encrypted
connection (TLS, port 47600) and still accepts only the certificate of your PC. No port has to be opened in the router.

## Install

Run `Nova_1.0.0_x64-setup.exe`. It installs for your Windows account only and needs no administrator rights.
Windows 10 (1903 or later) or Windows 11, 64-bit.

On first start:

1. Paste a Gemini API key in **Settings** for open questions, or run [Ollama](https://ollama.com). Device commands work without either.
2. Optional: download **smart search** in **Knowledge** so notes are found by meaning, not only by exact words.
3. Optional: in **Settings → Voice**, download the speech files and turn on **Listen for "Hey Nova"**. With a graphics card that
   has at least 3 GB of its own memory, choose **Best**: it understands Hindi, Hinglish and noisy rooms far better (634 MB).
4. Optional: download the **voice files** there too (399 MB). Replies are then spoken on this PC, sooner and without internet.

Say "Hey Nova". It also answers to "Jarvis".

Nova answers in the language you use: Hindi in Hindi, English in English. **Settings → Voice → Reply in** fixes one language.

Websites, searches and music open in your Windows default browser. **Settings** lets you choose another installed browser or
Nova's own window.

Closing the window keeps Nova in the tray, ready for your voice and your phone. `Ctrl+Alt+N` opens it; if another program uses that, Nova takes the next free one and shows it in **Settings**. Quit from the tray icon.

### Uninstall

Windows **Settings → Apps → Nova → Uninstall**. Tick "Delete the application data" to also remove notes, models,
settings, browser sign-ins and the saved API key. Leave it unticked to keep them for a later install.

## When something fails

| If this is down | Nova uses |
|---|---|
| Gemini | Ollama on this PC, and the other way round |
| First search site | A second source |
| Voice on this PC | Microsoft's online voice, then the voice built into Windows |
| Graphics card for speech recognition | The small speech model on the processor |
| Smart search model | Keyword search |
| Damaged settings or index file | Defaults or a fresh index; the damaged file is set aside |
| Both AI services | Device commands keep working, and the answer says what went wrong |

## Games

While a full-screen game runs, Nova closes the microphone, unloads its models, stops training and animations, and drops to
idle priority. Turn this off in Settings if you want to talk to it during a game.
With the **Best** speech model, recognition runs on the graphics card and keeps about 0.9 GB of its memory. A full-screen game gets
that memory back.

## What leaves your PC

| Sent | To | When |
|---|---|---|
| The conversation, and the notes or file text needed for that answer | Google Gemini | You ask an open question and Gemini is in use |
| Text and pictures of the screen | Google Gemini | Only during a screen task you asked for |
| Live pictures of the screen | Your approved phone, directly or through Tailscale, encrypted | Only while the live screen is open on the phone |
| Search words | Google Search through Gemini, DuckDuckGo, Google News, Wikipedia, YouTube Music | A web search or song is needed |
| City name | Open-Meteo, Wikipedia | You ask about the weather |
| The text of spoken replies | Microsoft's online voice | "Read replies aloud" is on, and the voice files are missing or the online voice is chosen |

Microphone audio is processed on this PC and is never sent or saved. The API key and the phone link key are kept in the data
folder, encrypted for your Windows account.
Log files hold no message text.

## Where your data is kept

The database, training data, what Nova learned, AI models, settings, paired phones, sign-ins and keys are in one folder. At first that is
`%LOCALAPPDATA%\com.bishalsarkar.nova`. **Settings → Storage** moves all of it to a folder on any drive of the PC: Nova
restarts, copies everything, checks the copy and only then removes the old one. If a copy fails, the old folder stays in use.
Only `location.json`, which says where the folder is, stays on drive C.

If the drive is missing at start, Nova says so and runs with a separate folder until the drive is back. On another PC, or after
Windows is reinstalled, the keys cannot be read: enter the API key again and pair the phone again.

## Development

| Folder | Contents |
|---|---|
| `crates/nova-core` | Engine: language, search, AI clients, voice, Windows control. No interface code |
| `src-tauri` | Desktop shell: window, tray, hotkey, built-in browser, installer |
| `ui` | Interface in plain HTML, CSS and JavaScript, no build step |
| `mobile` | Android app in Flutter |
| `scripts` | Release build and licence collection |
| `legacy` | The earlier Python version |

You need Rust 1.90+, Visual Studio Build Tools (C++), CMake, LLVM (`LIBCLANG_PATH`), Python 3, Node.js and
the [Vulkan SDK](https://vulkan.lunarg.com/sdk/home#windows) 1.4.335.0 (`VULKAN_SDK`). Version 1.4.370.0 refuses a shader of the bundled
whisper.cpp. `cargo test -p nova-core --no-default-features` builds the engine without it.

```powershell
cargo run -p nova
cargo test --workspace
./scripts/build.ps1
```

The last one runs the tests, collects licences and puts the installer into `dist/`. With Flutter and the Android SDK installed,
`./scripts/build.ps1 -Phone` builds the Android app as well.

Accuracy tests need the models and are skipped without them:

```powershell
$env:NOVA_EMBED_DIR = "$env:LOCALAPPDATA\com.bishalsarkar.nova\models\search"
$env:NOVA_WHISPER = "$env:LOCALAPPDATA\com.bishalsarkar.nova\models\voice\ggml-base-q5_1.bin"
cargo test -p nova-core --test retrieval_accuracy --test router_accuracy --test speech_accuracy -- --nocapture
```

`NOVA_DATA_DIR` runs the app on a separate data folder. `NOVA_LOG=debug` logs more.
Pushing a tag such as `v1.0.0` builds the installer and publishes a GitHub release.
