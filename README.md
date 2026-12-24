# Mali: black boxes under text for single frames

A small Android app (Rust, wgpu 30 on Vulkan, no Java) that shows a rendering bug on Mali GPUs. In single frames, at random, text drawn in a render pass that loads a color target shows on black boxes.

![Three frames in a row on the Galaxy A16: the middle one has black boxes under the text](boxes.png)

In that frame every tile the text pass draws into is black under the text: whole 16 x 16 tiles on the Mali-G68, whole 32 x 32 tiles on the Mali-G715 (box edges measured in the recordings, all at multiples of the tile size). The glyphs come out right on top of the black, and every tile the text does not touch keeps the sprites and the background.

![The same on the Pixel 8a, with 32 x 32 tiles](boxes-pixel.png)

It was cut down from a 2D game made with Bevy 0.20, which shows the same boxes. Each frame records the same render passes, in the same order, with the same formats, usages, load and store operations and blend states.

## Seen on

| Phone | GPU | Driver | Android | |
|---|---|---|---|---|
| Samsung Galaxy A16 5G (SM-S166V) | Mali-G68 | v1.r38p1-01eac0 | 17 | this app: 2 to 3% of frames |
| Google Pixel 8a | Mali-G715 | v1.r54p3-00eac0 | 17 | this app: 1 of 5,351 frames in three 30 s recordings at 60 Hz (the game: 3 of 4,202) |

Not on an Adreno 660 (Sony Xperia 1 III, Android 13, 60 Hz): this app 0 of 5,419 frames in three 30 s recordings, with the text band's brightness within 0.1 of a level throughout (a frame with the boxes drops it by 40); the game none either.

## Run it

Install `mali-tile-bug.apk` from the [latest release](https://github.com/abyssengine-net/MaliGpuBug/releases/latest) and open **Mali tile bug**:

```sh
adb install mali-tile-bug.apk
```

On the Galaxy A16 the boxes flash a few times a second.

To count them, `count.sh` records the screen for 30 seconds and lists the frames in which the text is darker than in the frames on both sides. It saves the first five as PNGs. It needs `adb`, `ffmpeg` and `ffprobe` on the `PATH`, and leaves the recording and its measurements beside it, named after the run.

```sh
sh count.sh run1
```

## Each frame

Five render passes, each recorded into its own wgpu command encoder (wgpu gives each its own `VkCommandPool`). As Bevy does, all five are recorded at the same time, each on its own thread. Then they are submitted together, in order, in one `vkQueueSubmit`. wgpu adds its own command buffers before them for the frame's buffer writes, and between them for the barriers.

| # | Pass | Attachments | Draws |
|---|---|---|---|
| 1 | `first_camera` | swapchain image: clear, store | the color target, copied with no blending (one fullscreen triangle) |
| 2 | `opaque_2d` | color target: clear, store; depth: clear, store | nothing |
| 3 | `transparent_2d` | color target: load, store; depth: load, store | four 1600 x 1600 sprites, one draw each, alpha blending, depth test with no writes |
| 4 | `ui` | color target: load, store | the text: 101 glyph quads in one instanced draw, alpha blending |
| 5 | `upscaling` | swapchain image: load, store | the color target, alpha blending (one fullscreen triangle) |

- **Color target**: `R8G8B8A8_SRGB`, the window's size (2340 x 1080 on the Galaxy A16), `COLOR_ATTACHMENT | SAMPLED | TRANSFER_SRC`, Bevy's main texture.
- **Depth**: `D32_SFLOAT`, `DEPTH_STENCIL_ATTACHMENT`.
- **Swapchain**: `R8G8B8A8_SRGB`, FIFO, 4 images.

Pass 1 comes from the game: a second camera that draws nothing shares the color target. Bevy copies its picture to the window first, while the color target still holds the frame before. The game camera's copy then blends over it.

## What it needs

Two system properties switch the conditions off. Set one, then start the app again:

```sh
adb shell setprop debug.malitilebug.threads 0   # record the five passes one after another on one thread
adb shell setprop debug.malitilebug.first 0     # leave out pass 1; pass 5 clears and copies with no blending
adb shell setprop debug.malitilebug.threads ''  # back to the default (on); the same for first
```

On the Galaxy A16, counted with `count.sh`'s method:

| threads | first | Dark frames |
|---|---|---|
| on | on | 33, 37, 44, 68, 72, 75 in recordings of 1,890 to 2,450 frames |
| off | on | 0 in 3,784 |
| on | off | 0 in 3,788 |

## Other things we checked

- **Validation**: Khronos validation layers 1.4.363.1, with synchronization validation on (`validate_sync`, `syncval_submit_time_validation` and `syncval_load_op_after_store_op_validation` set to `true`). No messages about synchronization or thread safety, and the boxes still show with them on. The only messages are four from spirv-val on the shader modules naga writes: VUID-StandaloneSpirv-None-10684, `Offset` decorations on variables in the Function storage class.
- **A capture of the game**: GFXReconstruct (Vulkan SDK 1.4.370.0) captured 3,000 frames of the game. gfxrecon-replay, which records everything on one thread, replayed them with no boxes: 0 in about 6,400 frames, at 60 and at 90 Hz. With the capture layer loaded, the game itself showed 15 and 21 in about 1,780 frames.
- **Frame rate**: this app runs at the display's 90 Hz. An earlier build paced to 60 frames a second showed the boxes too, and so does the game, at 60.

## Build it

Needs Rust with `rustup target add aarch64-linux-android`, an Android SDK with build-tools, a platform and the NDK, and Java for apksigner. On Windows, run it from Git Bash.

```sh
ANDROID_HOME=/path/to/android-sdk sh build.sh
```

It writes `mali-tile-bug.apk`, signed with the SDK's debug key. The source is `src/lib.rs` and its shaders, `src/frame.wgsl`.
