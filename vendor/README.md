# Crates we carry ourselves

Each is a published crate with a change that its own project has made, or
should make, and that no release has yet. `Cargo.toml` puts them in place of
the published ones (`[patch.crates-io]`). Drop one as soon as Bevy uses a
release that has the change.

## wgpu-hal 29.0.4

The published crate without its examples, and one change in
`src/vulkan/swapchain/native.rs`: a window picture that is not ready within a
second is a timeout, not a lost graphics card.

After `vkAcquireNextImageKHR`, wgpu waits for the picture's fence, a second at
most, and took the plain `VK_TIMEOUT` of that wait for an error of the driver:
it gave the device up, and the game died with

    Caught DeviceLost error: Unknown Unexpected error variant (driver implementation is at fault)
    Couldn't get swap chain texture: Validation

whenever the graphics card was busy for longer than that: while a big city is
loaded and other programs share the card (seen five times and more since
round 25). Now the picture is kept and waited for again at the next frame;
Bevy logs `Couldn't get swap chain texture: Timeout` and goes on. (Tried in
the game on 2026-12-24: twelve loads of big cities in a row beside three or
four other games on a full card, 93 pictures late, and it went on after each.)

The change is wgpu's own, https://github.com/gfx-rs/wgpu/pull/11000 (merged
on 2026-12-06, not in 31.0.1), carried over to 29.0.4, with the check of the
first wait that 30.0 has (https://github.com/gfx-rs/wgpu/pull/9405).
