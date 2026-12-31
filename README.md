# Snipt

<img src="docs/banner.jpg" alt="Snipt: screenshots and screen video for Windows, written in Rust">

**Snipt takes over from Snipping Tool.** Press Win+Shift+S, point at a window or at one panel inside it, click, and it is copied. Behind that
are drawing tools, whole-page captures, 60 fps video, GIFs, backgrounds, text and QR codes, in a program of 1 MB.
Written in Rust. One small installer, no account, no tracking.

[What it is](#what-snipt-is-and-why-you-would-want-it) · [Get it](#get-it) · [Highlights](#highlights) · [Everything it does](#everything-it-does) · [Shortcuts](#finding-your-way-around) · [Video](#video) · [Privacy](#privacy) · [Build it](#build-it)

## What Snipt is, and why you would want it

Snipt is a screenshot and screen recording program for Windows. It takes the place of Snipping Tool: once it runs, Print Screen and Win+Shift+S open Snipt, and Win+Shift+R starts a recording. It is free, it is about 1 MB, and it asks for no account.

**Point, don't drag.** Most screenshot tools make you drag a box and hope the edges are right. Snipt knows what is under the pointer: a window, one panel inside it, a table, a single card, even the Start menu or a right-click menu. Point at it, click, and exactly that part is on your clipboard. Turn the wheel for a bigger or smaller part, or drag a box when that is what you want.

**Finish it on the spot.** There is no second program to open. Draw arrows, shapes and numbers, highlight a line, write in English or Arabic, and blur what is private; one key finds e-mail addresses, phone numbers and card numbers and covers them. Set the capture on a background with a shadow and round corners and it is ready to post. Snipt also captures a whole page that scrolls, copies the text out of a picture, reads QR codes and picks colours.

**Video, and nothing lost.** Record the screen at 60 frames a second, up to 2160p, with the PC's sound, your microphone, both or neither, and turn a short recording into a GIF. Every capture of the last week can be brought back from Recent. Nothing you capture leaves your PC: Snipt only asks GitHub whether there is an update.

## Get it

1. Download **Snipt-Setup.exe** from the [latest release](https://github.com/zBashar/Snipt/releases/latest) and open it.
2. Windows may ask first, because the file is not signed: choose **More info**, then **Run anyway**, and say yes when it asks for permission to install.
3. Snipt installs like any other app, with a shortcut in the Start menu. A box lets it take the place of Snipping Tool. The installer file can be deleted afterwards.
4. Press **Win+Shift+S** or **PrtSc**.

For Windows 10 and 11, 64-bit. Updates arrive by themselves, and you can turn that off. To remove it: Settings > Apps > Installed apps.
Prefer no installer? **snipt.exe** from the same release runs from any folder.

## Highlights

| | |
| --- | --- |
| <img src="docs/point.jpg" alt="One panel of a window outlined under the pointer, with its size beside it"><br>**Point at a part, get that part.** The folder tree, the file list, a side bar, a table, one card. Turn the wheel for something bigger or smaller. | <img src="docs/markup.jpg" alt="A capture with a box, an arrow and a label drawn on it"><br>**Mark it up where it is.** Arrows, shapes, pen, highlighter, text in English and Arabic, numbers and blur. The copy keeps up with what you draw. |
| <img src="docs/background.jpg" alt="A capture set on a background with a shadow and round corners"><br>**Ready to show.** Paper, ink, orange, two gradients or the snip's own colour, with space, a shadow and round corners. | <img src="docs/hide.jpg" alt="An e-mail address covered with blur"><br>**Hide what is private.** One key finds e-mail addresses, phone numbers and card numbers, and covers them. |
| <img src="docs/recent.jpg" alt="The list of recent snips"><br>**Nothing gets lost.** Drag the note into any app, or bring back anything from the last week. | <img src="docs/record.jpg" alt="A window being recorded, with the recording bar under it"><br>**Record at 60 fps.** 1080p, 1440p or 2160p, with the PC's sound, your microphone, both or neither. Turn short ones into GIFs. |

## Everything it does

**Capture**
- An area, a window, a panel inside a window, a full screen, or the same area as last time
- **Artboards:** point at an artboard in Illustrator and you get that artboard, without its outline or the canvas around it
- **Whole pages:** click a page longer than your screen and Snipt scrolls it into one tall picture
- **The Start menu**, search, quick settings, notifications and right-click menus: open one, press the shortcut, and click it
- A delay of 3 or 5 seconds, for anything that closes as soon as you press a key
- A magnifier with the colour under the pointer, and a size to the pixel

**Share**
- Copied the moment you let go, as a picture and as a PNG or JPG file at once, so it goes into documents, chats, folders, e-mails and upload boxes
- **Drag the note** that says "Copied" straight into another program
- Six **backgrounds** with a choice of space, shadow and round corners
- **Hide e-mails, phone and card numbers** with one key
- **Pin** a snip on top of everything. Wheel to zoom, Ctrl+wheel to fade

**Mark up**
- Arrow, line, rectangle, ellipse, pen, highlighter, text, numbered steps and blur, in six colours and three sizes
- Everything stays movable, with undo and redo
- Blur adds noise as well as pixelating, so it cannot simply be worked back

**Record**
- MP4 at a steady 60 frames a second, in 1080p, 1440p or 2160p, encoded on the graphics card
- PC sound and microphone as two switches, which also mute while recording
- **GIFs** from recordings of up to a minute

**Read**
- **Copy text** from anything on screen, with the recogniser built into Windows. English and Arabic in one go
- **QR codes,** turned, tilted or light on dark, with a button to open the link
- **Pick a colour** and get its code

**Keep**
- **Recent snips:** the last week, one click from being copied, edited, pinned or saved
- Any snip that fits your screen can go back into the tools

**Make it yours**
- English and Arabic, laid out from right to left where it should be
- Light or dark, with glass menus that show softly what is behind them, if you like
- Eight styles, from Windows and Mac to Liquid Glass, in any colour you like
- Copy at once or show the tools first, your own shortcuts, your own folder
- Updates that check their download before using it

## Finding your way around

![The capture screen](docs/screen.jpg)

**Press PrtSc or Win+Shift+S.** The screen dims and Snipt's menu appears in the bottom-right corner with everything it can do.
Drag an area straight away, or pick something else from the menu first. The menu leaves as soon as you start selecting, and it is
never in your picture. When you are done it is gone until next time.

**Or just point.** Snipt outlines what is under the pointer and a click takes it. In File Explorer that is the folder tree, the file
list or the bar on top, and in a browser the page, its side bar or a table. Point at the title bar for the whole window. Turn the
wheel down for something smaller, such as one row or one card, and up for something bigger, all the way to the full screen.

Drag the menu by its header if it is in the way. The next time it is back in its corner. Point at a button and the menu says what
it does. The sliders button unfolds the settings:

| <img src="docs/widget.jpg" alt="The Snipt menu with the style page open, in Liquid Glass"> | <img src="docs/widget-arabic.jpg" alt="The same menu in Arabic"> |
|---|---|
| <img src="docs/menu.jpg" alt="The Snipt menu in the Clear style over the desktop"><br>**Glass.** Clear, Liquid Glass, Aero and Frosted show what is behind them. | <img src="docs/dark.jpg" alt="The Snipt menu in the Kashkool style, solid and dark"><br>**Or solid.** Windows, Mac, Linux and Kashkool, light or dark. |

**After a snip** a note appears in the corner for a few seconds. Drag it into another program, or use its buttons: Edit brings the snip
back with all the tools, Pin keeps it on top, Save puts it in your folder. The clock button in the menu opens your recent snips, where a
click copies one again and the same buttons are waiting. **Clear** deletes the pictures Snipt kept. Your own saved files and recordings stay.

To open the menu without taking a screenshot, press Ctrl+PrtSc, click the tray icon, or type "snipt" in the Start menu. Snipt adds
that Start menu shortcut the first time it runs.

| Shortcut | |
| --- | --- |
| PrtSc, Win+Shift+S | Capture an area |
| Shift+PrtSc | Capture the same area again |
| The same again, or Esc | Put it all away |
| Ctrl+PrtSc | Open just the menu |
| Win+Shift+R | Record video, and stop again |

Before selecting: 1 to 7 pick from the menu, 8 opens recent snips, the wheel picks a bigger or smaller part, arrow keys move by one pixel, Space slides the
selection, C copies the colour under the pointer. Tap or hold Ctrl for the tools. If you would rather always have the tools, choose
**Show tools** in the settings, and Ctrl copies straight away instead.

While marking up: V select, A arrow, L line, R rectangle, O ellipse, P pen, H highlighter, T text, N number, B blur,
1 to 6 colour, `[` `]` size, F background, X hide e-mails, phone and card numbers, Ctrl+Z undo. Enter copies and closes, Ctrl+S saves, Ctrl+P pins, Ctrl+T copies text,
Ctrl+L takes the whole page, Esc closes.

Pressing Esc a few times always gets you out of a capture: while typing, with another program in front, during a countdown, or with the
recording bar waiting. Once a recording is running, Esc is left to the program you are filming.

For launchers and stream decks: `snipt.exe area | screen | video | page | text | colour | again | recent | folder | quit`.

## Ready to share

Press **F** while marking up and the snip is set on a background, shown just as it will be copied. 1 to 6 choose the background, `[` `]` or
the wheel the space around it, S the shadow and C the round corners. The sixth background takes its colour from the snip. Pick any tool to
go on drawing, and the background stays. F again takes it off. Snipt remembers the look for next time.

Press **X** to cover e-mail addresses, phone numbers, card numbers and bank accounts (IBAN). Snipt reads the snip with the recogniser in Windows, on your PC, and puts a blur
over what it finds. Ctrl+Z takes them all off, Delete removes one. It can miss some, above all in small or unusual lettering, so look the
picture over before you send it.

## Video

![A finished recording, saved and copied](docs/recording.jpg)

Pick an area and a small bar appears under it. Press **Record**, then **Stop**. The bar and the orange frame are never in
the video.

**PC sound** and **Microphone** are two separate switches, and Snipt remembers them. Dark means it will be in the video.
While recording, the same two icons stay on the bar: click one to mute it for a moment. With both off, the file has no
sound track at all. The microphone is only opened while you record with it switched on.

| | A whole 16:9 screen | At most |
| --- | --- | --- |
| 1080p | 1920 × 1080 | 131 MB a minute |
| 1440p | 2560 × 1440 | 233 MB a minute |
| 2160p | 3840 × 2160 | 523 MB a minute |

A mostly still screen takes far less. Sound adds about 1.5 MB a minute. The number is the real height of the video, whatever you
select, and the bar shows the exact size. Choosing more than your screen has makes a bigger picture, not a sharper one.

The file always has exactly 60 frames a second, whatever the screen's refresh rate. Capture, colour conversion and
encoding all happen on the graphics card.

**GIF:** when a recording of up to a minute is done, the note has a GIF button, and so has the recording under recent snips. The GIF
has 20 pictures a second, no sound, and is at most 960 pixels wide or high. It lands next to the video and is copied, ready to paste.
Moving photographs and films make large GIFs. Windows, menus and pages stay small.

## How light it is

Measured on Windows 11 with two 2560 x 1440 monitors. The memory and time figures are from version 1.3 and will be measured again for 2.0:

| | |
| --- | --- |
| Program size | 1 MB |
| Private memory in the tray, before the first capture | 2 MB |
| Private memory in the tray, after a capture | 10 to 13 MB |
| Private memory while the capture screen is open | 65 MB, given back afterwards |
| Private memory while recording, in a separate process that ends with the recording | 110 to 220 MB, more at higher resolutions |
| Copying both screens and drawing the capture screen | 35 ms (75 ms the first time) |

Run `build\snipt-tests.exe bench` to time it on your PC.

## Replacing Snipping Tool

Print Screen, Win+Shift+S and Win+Shift+R belong to Windows. To answer them, Snipt uses a keyboard hook that looks for
those three shortcuts and passes every other key straight on. Nothing is stored or logged. It is one short function, `on_key` in
[src/app.rs](src/app.rs). Turn it off with **Replace Snipping Tool**, or quit Snipt, and Windows has them back.
No Windows setting is changed to do this.

## Updates

Once a day Snipt asks GitHub whether there is a newer release. If there is, it downloads it, checks it against the fingerprint
GitHub publishes for the file, puts it in place and tells you. Restart when it suits you, or do nothing and the next start is
the new version. **Check now** looks straight away. **Automatic updates** turns the daily check off.

**Test versions** is off at first. Turn it on to get changes before everyone else. They may have rough edges. Snipt then looks every
hour. Turn it off again and you stay on the version you have until a newer full release comes out.

This happens in a process of its own that ends right after. All of it is in [src/update.rs](src/update.rs).

### Publishing one

Raise the version in [Cargo.toml](Cargo.toml), commit and push to `main`. GitHub builds it, tests it and publishes the
release. Everyone's copy finds it within a day.

To try it first, raise the version and push to the branch `test` instead. That replaces the one test version there is, and only
copies with **Test versions** on get it.

## Privacy

Snipt goes online for one thing only: the update check above, which tells GitHub Snipt's version and, like any
visit to a website, your IP address. Turn it off and Snipt never goes online. Your captures are never sent anywhere.
Every snip is also a file in `%TEMP%\Snipt`, because that is the only way to paste it into a folder or an e-mail. Those files are your recent
snips. Snipt deletes them after a week, or when you press **Clear** there. Text, QR codes, e-mail addresses and phone numbers are read on
your PC and not kept. A link in a QR code is only opened if you press its button, and only if it is a web address.
To outline panels, it asks the program under the pointer where its parts are and what kind they are, the way a screen reader does. It never
asks what they say, and forgets it all when the capture ends. Settings are a small text file in
`%APPDATA%\Snipt`. Put an empty `snipt.ini` beside the exe to keep them there instead.
Artboards are found in the frozen picture of the screen, so nothing more is asked of the program for those.

## Known limits

- Panels inside programs that run as administrator, and inside some games and older programs, cannot be told apart. The window still can.
- A browser uses some more memory for a while after you point Snipt at a page: about 65 MB on a very long one, however many tabs are open.
- While a program running as administrator is in front, Win+Shift+S opens Snipping Tool, because Windows hides those keys.
- Colours can look washed out when capturing an HDR display.
- A snip larger than your screen, such as a whole page, cannot be brought back for editing. It can be copied, saved and pinned again.
- A snip dragged into a program that links to pictures instead of taking them in points at a file that is gone after a week. Save it first.
- Videos record one screen at a time.
- PC sound and microphone are mixed into one track. Wear headphones when using both, or the microphone picks up the speakers.
- Windows 10 draws a yellow frame round the screen while recording. It is not in the video. Windows 11 leaves it out.
- Recording needs Windows 10 version 2004 or later and a graphics card that can encode H.264, which nearly all can.
- Screen readers cannot read the menu yet. The keyboard works everywhere.
- The exe is not code-signed, so SmartScreen may ask before the first run.

## Build it

Snipt is written in Rust and built for Windows on Linux, or on Windows in WSL. Install [Rust](https://rustup.rs) and the MinGW
linker, then:

```
rustup target add x86_64-pc-windows-gnu
sudo apt install g++-mingw-w64-x86-64-posix
bash build.sh
bash build.sh test
```

That makes `build\snipt.exe` and `build\snipt-tests.exe`. Run the tests on Windows: `build\snipt-tests.exe build\shots`.
They do not touch your clipboard, mouse or settings. They also render every screen to `build\shots`, and
`build\snipt-tests.exe pictures docs` draws most of the pictures on this page.
`build\snipt-tests.exe encode 0 2560 1440 2160 5 out.mp4` shows whether a PC keeps up with 2160p.
`python tests\update_test.py` updates a running copy from a pretend GitHub.

| File | |
| --- | --- |
| `src/app.rs` | Tray, shortcuts, where captures go |
| `src/overlay.rs` | Selecting and marking up |
| `src/anim.rs` | Motion: how windows arrive, leave and glow |
| `src/parts.rs` | Finding the panels inside a window |
| `src/frames.rs` | Finding artboards, and the picture in a video preview |
| `src/flyouts.rs` | The Start menu and other things that stay in front of everything |
| `src/capture.rs`, `src/hdr.rs` | Reading the screen, also with HDR on |
| `src/output.rs` | The clipboard, files and folders |
| `src/widget.rs` | The menu and its settings |
| `src/popups.rs`, `src/drag.rs` | The note after a snip, dragging it out, pins |
| `src/history.rs` | Recent snips |
| `src/backdrop.rs` | Backgrounds |
| `src/private.rs` | Finding e-mail addresses, phone numbers, cards and accounts |
| `src/qr.rs` | Reading QR codes |
| `src/update.rs` | Updates |
| `src/shapes.rs` | Arrows, labels, blur |
| `src/stitch.rs`, `src/longpage.rs` | Whole pages |
| `src/ocr.rs` | Copying text |
| `src/video.rs`, `src/sound.rs`, `src/recordbar.rs` | Recording video, its sound, and its bar |
| `src/gif.rs` | GIFs |
| `src/late.rs` | Loading video and network parts of Windows only when they are needed |
| `src/surface.rs`, `src/icons.rs` | Drawing, colours, icons |
| `src/settings.rs`, `src/words.rs` | Settings, and all the words in both languages |

## Licence

[MIT](LICENSE). The typeface and icons have their own open licences, see [THIRD_PARTY.md](THIRD_PARTY.md).

## 🍵 Buy me a cup of tea

Snipt is free. If it helps you, you can [buy me a cup of tea](https://github.com/sponsors/zBashar).
