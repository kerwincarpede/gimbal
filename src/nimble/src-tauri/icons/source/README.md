# App icon source

Every file in `../` is generated from the SVGs here: Nimble's mark (three windows, the last one tilted above its slot) on a rounded accent tile. `app-icon.svg` is the full icon; `app-icon-small.svg` leaves out the slot and window buttons, which blur at small sizes. See [design.md](../../../../../docs/standards/design.md#the-mark) for the mark itself.

From `src/nimble/`, generate both sets:

```sh
npm run tauri icon src-tauri/icons/source/app-icon.svg -- -o /tmp/nimble-icons
npm run tauri icon src-tauri/icons/source/app-icon-small.svg -- -o /tmp/nimble-icons-small
```

Then copy over the files that already exist in `src-tauri/icons/` (skip the generated `android/`, `ios/` and `64x64.png`): `32x32.png`, `Square30x30Logo.png` and `Square44x44Logo.png` from the small set, everything else from the full set. Copy the small set's `32x32.png` to `public/icon.png` for the favicon, and `app-icon.svg` to `src/nimble-docs/src/assets/logo.svg` and `src/nimble-docs/public/favicon.svg` for the docs site.

`tray-icon.svg` is the macOS menu bar icon: the small mark alone, in black outline with the stray tile filled, which macOS tints as a template image. Keep it at exactly 44 × 44 px: macOS draws a tray image at one point per pixel, capped at 22 pt tall, so 44 px lands one-to-one on a Retina display. Any other size gets resampled and blurs. The mark fills about 33 px of it, leaving the same margin as other menu bar icons. From `src/nimble/src-tauri/icons/`, render it with:

```sh
rsvg-convert -w 44 -h 44 source/tray-icon.svg -o tray-icon.png
```
