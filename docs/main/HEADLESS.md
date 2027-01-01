# Running without a graphics card

The command line renders on any machine with a Vulkan driver, a server or
a container without a graphics card included: a **software driver** runs
the shaders on the processor. It draws the same pictures, slowly.

## Linux

The software driver is Mesa's lavapipe. On Ubuntu and Debian:

```bash
sudo apt install mesa-vulkan-drivers
```

To build from the source as well:

```bash
sudo apt install pkg-config libasound2-dev
cargo build --release
./target/release/FractalArtEditor export -i picture.fae -o picture.png
```

Nothing else is needed: no display, no window system.

## Which device is in use

Each export says so once, before it renders:

```
Rendering on: NVIDIA GeForce GTX 1660 SUPER (Vulkan)
Rendering on: llvmpipe (LLVM 20.1.2, 256 bits) (Vulkan) -- a software renderer, on the processor: slow
```

The name and the word in brackets are the driver's and the graphics
interface's. `(Gl)` means no Vulkan driver was found and OpenGL stood in
for it: install one. With `Failed to find adapter` there is neither.

With several drivers installed, a graphics card is taken before a
software one. To choose, name the driver's file:

```bash
ls /usr/share/vulkan/icd.d/
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json FractalArtEditor export ...
```

`lvp` is lavapipe; older releases of Mesa name the file
`lvp_icd.x86_64.json`. An older Vulkan loader knows the variable by its
former name, `VK_ICD_FILENAMES`.

## What to expect

- **Flames** cost what their samples cost. A new config asks for
  1,000,000,000, which took about 30 seconds on two processor cores (one
  measurement, December 2026). For a quick look ask for fewer, in the
  script: `config.set("max_iterations", 50000000);`.
- **Escape-time pictures and simulations** cost the picture's size times
  the iterations or steps. Try 480 by 270 first.
- **Path tracing** and deep zooms are the slowest by far.
- **Use a release build**, always: `cargo run --release -- export ...`.

`generate` and `solid-samples` use no graphics device at all.

## Windows and macOS

Windows needs a Vulkan driver, which every graphics card's driver brings;
without one OpenGL is tried. macOS renders through Metal and always has a
device.
