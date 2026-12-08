<p align="center"><img src="icon/icon.png" width="128" alt="focusmask icon: a page of text, dimmed except one bright line band"></p>

# focusmask

focusmask dims your screen except one area, so you can read one part of a page at a time. It is a macOS menu bar app written in Rust. The release binary is about 420 KB and uses almost no CPU while the area stands still.

The area can follow your cursor, follow it only up and down (handy for code and PDFs), or stay where you put it. While the mouse is inside the area, keys and clicks reach the app below, so you can keep scrolling, typing and selecting text.

## Demo

[![focusmask demo: the screen is dimmed except one band of text, with the settings toolbar at the bottom](demo/poster.jpg)](demo/focusmask-demo.mp4)

Click the image to play the demo video.

## Features

- **Dimmed screen:** everything outside the area is dimmed, at an opacity from 0.5 to 1.0.
- **Rounded hole:** the area has rounded corners, a soft inner shadow and a faint glow, so it looks punched through the mask.
- **Three follow modes:** no follow, vertical follow (the default, up and down only), or full follow.
- **One shortcut:** Ctrl+Option+Z steps through off, on and settings.
- **Select with the mouse:** drag anywhere outside the area to draw a new one, like the Cmd+Shift+5 screenshot tool.
- **Settings toolbar:** a dark toolbar at the bottom of the screen shows every option and its key.
- **All displays:** optionally dim every other display too.
- **Quiet:** optionally turn on Do Not Disturb while the mask is on. Music keeps playing.
- **Zen:** copy the area and slide it to the middle of the display, on a dark background.
- **Stays on screen:** the area never goes past the edge of its display.

## Requirements

- macOS 14 or later.
- A Rust toolchain (`cargo`), for example from [rustup](https://rustup.rs) or Homebrew.
- The Screen Recording permission, for zen only. The rest of focusmask needs no permission.

## Install

1. Clone the repository:
   ```bash
   git clone https://github.com/vcaen/focusmask.git
   ```
2. Build and install the app into `/Applications`:
   ```bash
   cd focusmask && ./bundle.sh
   ```
3. Open **focusmask** from Applications or Spotlight. An eye icon appears in the menu bar. There is no Dock icon.

To start focusmask when you log in, add it in **System Settings → General → Login Items**.

## Use

### States

Ctrl+Option+Z steps through three states:

1. **Off:** nothing on screen.
2. **On:** the mask is on, and the menu bar shows which of mask, follow, vertical, quiet and zen are on (light grey: on, dark grey: off). On a display with a notch, these indicators sit on both sides of the notch, on a black background.
3. **Settings:** the mask is on, the full toolbar shows at the bottom of the screen, and you can select or move the area.

In both on and settings, the mouse position decides who gets your keys and clicks:

- **Mouse inside the area:** the app below gets them.
- **Mouse outside the area:** focusmask gets them.

Ctrl+Option+Z always reaches focusmask.

A click on the menu bar icon opens or closes settings.

### Mouse

When the mask is on:

- **Click outside the area:** opens settings.
- **Drag outside the area:** selects a new area.

In settings:

- **Drag outside the area:** selects a new area. With the mask off, a drag anywhere selects a new area and turns the mask back on.
- **Click outside the area:** closes settings and keeps the mask on.

In both:

- **Drag just outside an edge or corner of the area:** resizes the area. The cursor shows a resize arrow there.

The round handle at the bottom right corner of the area shows while the mouse is near it:

- **Drag the handle:** moves the area.
- **Click the handle:** turns full follow on or off. Full follow keeps the cursor on the handle, and the handle is light grey while it is on.

Dragging a new area turns following off, so the area stays where you put it.

### Keys (mouse outside the area)

| Key | Action |
| --- | --- |
| F | Mask and area on / off |
| V | Vertical follow on / off (follows the cursor up and down only) |
| C | Full follow on / off (follows every cursor movement, with the cursor on the handle) |
| D | Dim all displays on / off |
| N | Quiet (Do Not Disturb while the mask is on) on / off |
| Z | Zen on / off |
| Right / Left | More / less opacity |
| Up / Down | Taller / shorter area |
| Esc | Open or close settings (or leave zen) |

C and V turn each other off.

### Zen

Zen copies the area and slides it to the middle of its display, on a nearly black background. This puts the text you read in the center of your view.

- **Start:** press Z or click **Zen** in settings.
- **Leave:** press Esc or Z, or click anywhere. The copy slides back over the area.
- **Limit:** the copy is a still image, so it does not change while zen is on.

### Command line options

The app reads these options when you start the binary directly, for example `/Applications/focusmask.app/Contents/MacOS/focusmask --show -o 0.9`.

| Option | Effect |
| --- | --- |
| `-o, --opacity <0.5-1.0>` | Mask opacity (default 0.75) |
| `-w, --width <px>` | Area width (default 1200) |
| `-h, --height <px>` | Area height (default 160) |
| `--no-follow` | Start with following off |
| `--follow` | Start with full follow (default: vertical follow) |
| `--all-displays` | Dim the other displays too |
| `--quiet` | Turn on Do Not Disturb while the mask is on |
| `--show` | Turn the mask on at start |
| `--mode` | Open settings at start |
| `--help` | Print the help |

## Setup for optional features

### Quiet (Do Not Disturb)

Quiet needs two Shortcuts, because macOS has no public API that lets an app turn on Do Not Disturb. focusmask runs `focusmask on` when the mask turns on and `focusmask off` when it turns off or you quit.

1. Build the two Shortcuts:
   ```bash
   ./shortcuts/make.sh
   ```
2. Double-click `shortcuts/focusmask on.shortcut`, then click **Add Shortcut**.
3. Double-click `shortcuts/focusmask off.shortcut`, then click **Add Shortcut**.

You can also create them by hand in the Shortcuts app. Each one has a single **Set Focus** action that turns Do Not Disturb on or off.

### Zen (Screen Recording permission)

Zen needs the Screen Recording permission, because it copies pixels that other apps draw.

1. Start focusmask. It asks for the permission at start, before the mask can cover the prompt.
2. Click **Open System Settings** and turn on **focusmask**.
3. Quit focusmask with the power button on the toolbar, then open it again.

If you press Z without the permission, focusmask turns the mask off and opens the right page of System Settings.

### Keep the permission across rebuilds

macOS ties the Screen Recording permission to the app's code signature. `bundle.sh` signs the app ad hoc by default, which gives each build a new signature, so macOS asks again after every rebuild. A local signing certificate keeps the signature stable:

1. Create a self-signed code signing certificate named `focusmask dev`:
   ```bash
   cat > /tmp/fm.cnf <<'EOF'
   [req]
   distinguished_name = dn
   x509_extensions = ext
   prompt = no
   [dn]
   CN = focusmask dev
   [ext]
   basicConstraints = critical,CA:false
   keyUsage = critical,digitalSignature
   extendedKeyUsage = critical,codeSigning
   EOF
   /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -keyout /tmp/fm.key -out /tmp/fm.pem -days 3650 -config /tmp/fm.cnf
   /usr/bin/openssl pkcs12 -export -inkey /tmp/fm.key -in /tmp/fm.pem -name "focusmask dev" -out /tmp/fm.p12 -passout pass:focusmask
   ```
2. Import it into your login keychain, then delete the key files:
   ```bash
   security import /tmp/fm.p12 -k ~/Library/Keychains/login.keychain-db -P focusmask -T /usr/bin/codesign && rm /tmp/fm.key /tmp/fm.p12
   ```
3. Trust it for code signing only. macOS asks for your password:
   ```bash
   security add-trusted-cert -r trustRoot -p codeSign -k ~/Library/Keychains/login.keychain-db /tmp/fm.pem
   ```
4. Run `./bundle.sh` again. It signs with `focusmask dev` whenever that certificate exists.
5. Reset the old permission, then grant it once more:
   ```bash
   tccutil reset ScreenCapture local.focusmask
   ```

## How it works

focusmask uses a few native macOS features and no helper processes:

- **Shortcut:** a Carbon global hotkey, which needs no Accessibility permission.
- **Mask:** a borderless panel above all windows. Core Animation draws the dim layer with a rounded hole, its shadow and the glow.
- **Clicks:** macOS sends clicks on fully clear pixels to the window below, so clicks inside the hole reach your app, while the dimmed part catches clicks.
- **Focus:** the mask is a non-activating panel, so clicking it does not take focus from the app you read in.
- **Cursor:** the private `SetsCursorInBackground` connection property lets focusmask show the hand and resize cursors while another app is in front.
- **Following:** a 120 Hz run loop timer moves the area, and it runs only while following is on.
- **Zen:** `screencapture` copies the area, and two Core Animation layers slide the copy and fade the background.

All the code is in [src/main.rs](src/main.rs). The app icon is drawn by [icon/make-icon.swift](icon/make-icon.swift):

```bash
swift icon/make-icon.swift
```

## Limits

- **Dock:** while the mask is on, it covers the Dock, so a click there opens settings. The menu bar stays clickable: it shows at full brightness while the mouse is on it.
- **Clicks near the hole edge:** the inner shadow makes a few points around the inside edge of the hole catch clicks.
- **Settings remembered:** focusmask does not save settings between launches. Use the command line options to change the defaults.
- **Quiet:** it does nothing until you add the two Shortcuts, and a missing Shortcut fails without a message.

## License

[MIT](LICENSE)
