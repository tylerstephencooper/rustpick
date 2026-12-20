<h1 align="center" style="font-family: Terminus, monospace;">rustpick</h1>

A fast, minimal color picker, drawn on the GPU with [GPUI](https://gpui.rs).

- pick from a field, an image, the screen, or any color you type or paste
- tonal palettes in OKLCH: shades, analogous, complement, split, triad, square, or taken from an image
- copy as hex, rgb, hsl, hwb, oklch, lab, lch, hsv, cmyk; export palettes as css, tailwind or json
- wcag contrast, opacity, undo, saved colors, share links

Runs on WebGPU, or WebGL2 where that is missing.

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.22.2 --locked

trunk serve --open
trunk build --release
cargo test
```

## license

Source available for personal use. All Rights Reserved.
