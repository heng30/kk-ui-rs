# kk-ui-rs

[中文](README.zh-CN.md)

A Rust port of [KK_UI](https://gitee.com/keysking/kk_ui): a runtime for monochrome menu UIs.

Ships a home icon picker (static XBM or animation), nestable menus, read-only info pages,
application-drawn pages, integer and switch editors, segmented choice rows, bit-mask rows,
enum choice dialogs, a single-line input field with an on-screen keyboard, confirm boxes,
message boxes, a loading dialog and toasts. The canvas size is up to the application, the
layout has a fixed 16 px row height, and the taller the screen the more rows a menu shows.
Interaction uses only three keys — up, down, OK: each on-screen keyboard row has a line-break
button at both ends, up/down move within the row, OK steps on a button to change lines, and the
cursor stays put so the same key can be pressed repeatedly. Slides and scrolls in the newer
components are driven by fixed-point springs. Copy is written at compile time as English +
Chinese pairs, and a single `KkUi::set_locale` call switches languages for the whole screen.
The crate also carries timers, frame-time stats, settings persistence and fixed-point
trigonometry for the application to wire up as needed.

```text
application pages and business logic (outside this crate)
      ↓
   kk-ui-rs      ← this crate: navigation, input, animation, drawing
      ↓
 1 bit framebuffer    ← Frame::buffer()
      ↓
display driver (implemented by the application)
```

## Dependencies

The library itself depends only on `core`: no external crates, no `alloc`. `build.rs` uses
`encoding_rs` to decode the GBK table, but that is build-time only and never reaches the final
image. You can run rendering tests with a plain `cargo build` on the host (`#![no_std]`, but no
peripherals involved).

## Usage

```rust
use kk_ui::{App, Frame, Input, KkUi, Status};

// The framebuffer is provided by the application; its size is `Frame::buffer_len(width, height)`.
const WIDTH: i16 = 128;
const HEIGHT: i16 = 64;
let mut buffer = [0u8; Frame::buffer_len(WIDTH, HEIGHT)];
let mut ui = KkUi::new(&MY_APP, &mut buffer, WIDTH, HEIGHT);
ui.init();

loop {
    let now_ms = /* monotonic milliseconds */;
    ui.update(now_ms, Input { keys: 0, encoder_delta: 0 });
    if ui.take_frame_ready() {
        blit(ui.frame()); // send the `width × height` 1 bit canvas to the screen
    }
}
```


An application-drawn page implements `CustomPageHandler` and hangs off `App.routes` as a route:
entry `n` of the route table is page number `n + 1`, page data lives on the route itself, and
there is no second table to keep in sync:

```rust
use core::cell::Cell;

static MY_PAGE: MyPage = MyPage::new();

static MY_ROUTE: PageRoute = PageRoute::Custom(&MY_PAGE);
static ROUTES: [&PageRoute; 1] = [&MY_ROUTE];

static MY_APP: App = App {
    root_page: &MY_ROUTE,
    routes: &ROUTES,
    // ...
};

impl CustomPageHandler for MyPage {
    // Callbacks only get `&self`; keep mutable state in `Cell`/`Shared`.
    fn on_enter(&self, ui: &mut Runtime, page: &'static PageRoute) {}
    fn on_input(&self, ui: &mut Runtime, page: &'static PageRoute, event: InputEvent) {}
    fn on_tick(&self, ui: &mut Runtime, page: &'static PageRoute, now: u32) -> bool { false }
    fn on_draw(&self, ui: &mut Runtime, page: &'static PageRoute, x_offset: i16, clip_x: i16, clip_width: u16) {
        let frame = ui.frame_mut();
        let (width, height) = (frame.width(), frame.height());
        // frame.draw_text / draw_rbox / ...
    }
}
```

## Bilingual copy

Titles, labels and row names in the description tables are `Phrase` values fixed at compile
time (one English + one Chinese string); the current language is picked at draw time, so
switching languages needs no per-string edits:

```rust
use kk_ui::{Locale, Phrase};

static TITLE: Phrase = Phrase::new("Settings", "设置");
static MODEL: Phrase = Phrase::same("ESP32-C3"); // identical in both languages

ui.set_locale(Locale::Zh); // switch language and redraw the whole screen
```

`phrases!` declares a batch of `Phrase` values, and text built with `Text::phrase(&TITLE)`
follows the language; `Text::set()` still writes single-language content and stops translating
once called. Application-drawn pages read the current language with `kk_ui::locale()`.

## Animations and static icons

### Animated icons (`anim-icons`, off by default)

483 icons8 animations, each in 32 / 48 / 64 variants; **one static per variant**, so only the
variant you reference is linked in (28 frames per animation):

| Size | Static name | Per frame | Whole animation |
|---|---|---|---|
| 32×32 | `ACTIVITY_32` | 128 B | 3.5 KiB |
| 48×48 | `ACTIVITY_48` | 288 B | 7.9 KiB |
| 64×64 | `ACTIVITY_64` | 512 B | 14.0 KiB |

```toml
kk-ui-rs = { version = "0.5", features = ["anim-icons"] }
```

```rust
use kk_ui::{anim_icons::ACTIVITY_64, draw_anim_icon, draw_anim_icon_at, Frame};

// Frame 12 with its top-left corner at (8, 8); the size comes from the static itself.
draw_anim_icon(&mut frame, 8, 8, &ACTIVITY_64, 12);
// Pick the frame from elapsed milliseconds: 24 fps, looping.
draw_anim_icon_at(&mut frame, 8, 8, &ACTIVITY_64, elapsed_ms);
```

`AnimIcon { size: IconSize, frames: &'static [u8] }`: `IconSize` is `Px32` / `Px48` / `Px64`
(`px()`, `frame_len()`, `ALL`); each frame is `size × size / 8` bytes laid out exactly like the
`Frame` buffer, and `frame_count()` gives the frame count. Animations you never reference stay
out of the firmware — measured on an empty program: 435 KiB, plus 3.5 KiB for one extra 32
variant.

Put your own animations in `<your crate>/assets/icons/animators/<name>.{32,48,64}.bin` and
declare them with the macro (paths are built from `CARGO_MANIFEST_DIR`, so no relative paths):

```rust
kk_ui::anim_icons! {
    /// 32×32 spinner.
    SPINNER_32 = "spinner" @ Px32,
}
```

Home entries can animate too (which also needs `anim-icons`): the component redraws the whole
page at 24 fps, while a home screen with only static icons never redraws:

```rust
static HOME_ITEMS: [HomeItem; 1] = [HomeItem {
    label: Phrase::new("Animation", "动图"),
    icon: HomeIcon::Anim(&ACTIVITY_32), // static icons are HomeIcon::Static(XBM)
    target: &ROUTE_ANIMS,
}];
```

### Static icons

The crate ships four 32×32 XBMs (`assets/icons/statics/`): `ICON_SETTINGS`, `ICON_MONITOR`,
`ICON_WAVE` and `ICON_ABOUT`. Draw one with `draw_xbm(frame, x, y, 32, 32, ICON_SETTINGS)`, or
hand it straight to `HomeIcon::Static(ICON_SETTINGS)`. Your own icons work the same way:

```rust
kk_ui::static_icons! {
    /// 32×32 gear.
    ICON_GEAR = "gear",
}
```

The `.bin` goes to `<your crate>/assets/icons/statics/gear.bin`, generated from an image with
`kkui-tool icon`.

## Fonts: global cache + embedded bitmaps (`cjk-fonts`)

The whole UI uses a single current font, kept in a crate-global cache; pages and dialogs no
longer hold their own. `Frame::draw_text` / `Frame::text_width` read it directly. Call the
setter once during initialization:

```rust
// With the cjk-fonts feature the embedded font is the default; no call needed at init.
// To use your own 16×16 font:
kk_ui::set_font(&MY_GLYPHS);
// To go back to the embedded one:
kk_ui::set_font(&kk_ui::cjk::GLYPHS);
```

A font is three parallel static tables (bitmaps / widths / codepoints); your own tables just
have to use the same layout:

```rust
pub struct Glyphs {
    pub bitmaps: &'static [u8],     // 32 bytes per glyph, 16 rows × 2 bytes, MSB leftmost
    pub widths: &'static [u8],      // pixel width: 16 for full-width, actual width otherwise
    pub codepoints: &'static [u8],  // u16 little-endian, ascending, binary search
}
```

Without `cjk-fonts` no font is set initially, text drawing is a no-op and you must call
`set_font` first.

With `cjk-fonts`, `build.rs` extracts the data from the vendored `assets/fonts/unifont.bdf` at
compile time, writes it into `OUT_DIR` and embeds it in the library: GB2312 common hanzi Chinese
punctuation, full-width characters and box drawing, plus all ASCII letters in both cases and the
common English symbols, so mixed Chinese/English text (`FPS: 80%`, `返回Back`) draws directly:

```bash
cargo build --features cjk-fonts
```

```rust
let mut frame = Frame::new(&mut buffer, 128, 64);
// Frame's text API uses the global font; you can also query the embedded font directly.
frame.draw_text(0, 0, "屏幕亮度：80% FPS: 30");

if let Some(bitmap) = kk_ui::cjk::GLYPHS.glyph('中') {
    // 16×16 bitmap, MSB leftmost, 2 bytes per row
}
```

Glyphs are fixed at 16×16: full-width characters advance 16 px, half-width ones (ASCII and the
narrow characters of the full-width block) use their original BDF width. Codepoints are found by
binary search; the font holds about 7170 glyphs (95 ASCII + 6763 GB2312 hanzi + Chinese
punctuation, full-width characters, box drawing) and adds about 245 KB to the library.
`assets/fonts/unifont.bdf` is a copy kept in the repository (9 MB), so machines without Unifont
installed still build; without `cjk-fonts` none of it is compiled at all.

## Resource tool `kkui-tool`

The only binary in the crate (`bin/kkui-tool.rs`). Its `clap` / `image` dependencies sit behind
the `tool` feature, so installing it means enabling the feature:
`cargo install --path . --features tool` (locally, use
`cargo run --bin kkui-tool --features tool --`).

```text
kkui-tool font <dir or file>... [--out font]  # collect characters, emit 3 font tables + text.txt
kkui-tool icon <image or dir>... [--size 32] [-o out]   # png/jpeg/webp → XBM bitmap (raw .bin)
```

`font` takes characters from two sources: **printable ASCII (English letters, digits,
punctuation) is always included**; Chinese comes from scanning — in a directory only `.rs` files
are read (`target`/`.git`/`node_modules` are skipped) and only characters inside string and char
literals count, **comments (including `///` doc comments) do not**. Non-`.rs` files passed
explicitly are treated as plain text and contribute every character, which makes it easy to feed
a previously generated `text.txt` back in.

Characters are extracted from `assets/fonts/unifont.bdf` in ascending codepoint order into three
parallel tables shaped exactly like `build.rs` produces; `include_bytes!` them into a `Glyphs`
and hand it to `set_font`. The `text.txt` next to them lists the collected characters. The BDF is
`include_bytes!` into the tool at compile time (hence the roughly 21 MB installed binary), so
there is no font path to pass and no dependency on the `cjk-fonts` feature; which codepoints are
available is decided by the BDF, and characters it lacks are listed but left out of the tables.

`icon` scales the image to `--size` square and binarizes it (dark counts as lit, transparent as
off), then writes raw binary in the bit order of `draw_xbm`: least significant bit first, rows
aligned to 8 pixels, 32×32 being exactly 128 bytes.

Inputs may be several files, or directories (scanned recursively, only `png`/`jpg`/`jpeg`/`webp`).
With a single output `-o` is a file path; with more than one it is a directory (created when
missing) and each file is named after its source image stem plus `.bin`. Without `-o` the results
land next to their sources. Two images resolving to the same output name fail the run instead of
silently overwriting each other.

The `Makefile` in this directory wires both steps together: `make` generates the font for
`examples/sim` and then runs the simulator, `make font` only generates the font, and
`make snapshot` produces a headless screenshot.

## Local simulator (host)

The `sim` feature builds a small harness (`kk_ui::sim`, source in `src/sim.rs`) that shows the
1 bit canvas in an eframe window and injects window keys into the application. The library stays
`#![no_std]`; without the feature neither `eframe` nor `png` is pulled in.

```rust
kk_ui::sim::run(
    kk_ui::sim::Options { title: "demo", width: 160, height: 120, scale: 2 },
    move |ctx| {
        // Called once per frame: ctx.now is a millisecond timestamp, ctx.keys the held keys
        ui.update(ctx.now, Input { keys: ctx.keys, encoder_delta: 0 });
        ctx.show(ui.frame()); // hand over the canvas to display this frame
    },
)?;
```

The window has a fixed size, with canvas and key row centred, and a row of large buttons along
the bottom (Up/Down/OK/Snap) equivalent to the keyboard: `↑`/`←`/`k`/`h` up, `↓`/`→`/`j`/`l`
down, enter for OK, `S` to save a `sim-<n>.png`. Screenshots are 8-bit greyscale PNGs and
`kk_ui::sim::save_png(frame, scale, path)` can be called directly, so headless debugging needs no
window at all.

`examples/sim/` is a complete example. Headless mode
`cargo run --example sim --features "sim anim-icons" -- --snapshot out.png --steps 40` lets the
demo run 40 beats before writing the file.

## License

MIT, following upstream KK_UI. The static icons come from the upstream standard demo; the
animations are rasterized from icons8.com animated icons, which require crediting icons8.com in
your project when used for free.
