# Changelog

Notable changes per release. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/). `scripts/publish` uses the section of the version it releases as the release notes.

## [Unreleased]

- `find` is written without a let chain, so `gamemeta-core` builds on `rust-version` 1.87 again (0.11.0 needed Rust 1.88).
- Docs brought up to date with the code (design status and crate list, the gate's steps, the portability checks, the crates.io order).

## [0.11.0]

- `find`: the folders that hold games on a disk, from directory listings the caller supplies (`find::find`, or `find::Walk` to list many
  folders at once). A folder is a game folder when it holds a file only one system uses (`.gba`, `.nds`), or files with shared extensions
  (`.zip`, `.iso`, `.bin`) while it or a folder above it is named for a system that holds them (`PS2/Game One/one.iso`). Emulator data
  never counts: hidden folders, Android's per-app and media folders, and folders named like emulator data (`bios`, `saves`, `states`,
  `shaders`, `cores`) are not entered, a folder that is mostly saves, states or shaders is not a game folder, and numbered content pieces
  of an extracted dump (`00000000.app`) are not games, except the one game piece of an installed title's `content` folder. A parent holding
  two or more game folders is one library root, otherwise the game folder itself; a volume is never a root. Each folder says which system it
  holds when the evidence agrees. Extensions that thousands of apps use for other things (`.dat`, `.pak`, `.jar`, `.hex`) need a folder named
  for a system. Callers add systems, extensions and folder names with `Hint`s, and cap depth (6) and folder count (100000).
- C API `gm_find_new`, `gm_find_requests`, `gm_find_feed`, `gm_find_done`, `gm_find_finish`, `gm_find_root_*`, `gm_find_folder_*` and
  `gm_find_free`; Kotlin `GameFinder.find` (lists folders in parallel, `FoundRoot`, `FoundFolder`, `SystemHint`); `gamemeta find <folder>...`
  and `gamemeta_json::find_root`.

## [0.10.0]

- `group`: which files of a folder make one game and which one a player opens (`group::group`). A `.cue` or `.gdi` with its tracks, a CloneCD
  `.ccd` with its `.img` and `.sub`, an Alcohol `.mds` with its `.mdf`, a playlist (`.m3u`, nested ones too) with the discs it lists, `Disc 1`,
  `Disc 2` files of one title with no playlist (launched by disc one), and folder games (Xbox `default.xbe`, Wii U `code/*.rpx`, PS3
  `PS3_GAME/USRDIR/EBOOT.BIN`) are one entry each, with the other files as members that are never entries of their own. Sheets are read by the
  caller (`read`), names match ignoring case, a sheet that cannot be read names nothing, macOS `._` sidecars are dropped.
- `dedupe`: the same game listed twice (`dedupe::clusters`, `same_game`, `title_of`, `format_rank`). Header ids first (a shared id is one game,
  ids with none shared are two), then the title without its tags compared with the region and revision tags (`(USA)`, `(Rev 1)`); a missing
  region fits any. A cluster lists its best form first: playlist, `.chd`, sheet, bare ROM, archive.
- Rust only for now: no C, Kotlin or CLI binding for either module yet.

## [0.9.0]

- `system`: which system a game file belongs to (`system::identify`). The file's header first (an Xbox image or `default.xbe`,
  a PlayStation `SYSTEM.CNF` with `BOOT` or `BOOT2`, a PSP or PS3 `PARAM.SFO`, a GameCube or Wii disc, a Saturn, Sega CD or
  Dreamcast disc, and every cartridge, DS, 3DS, Wii and Vita format), then the nearest folder named for a system (`XBOX`, `PSX`,
  `ps1`, `n3ds`, `Sony - PlayStation 2`: case and punctuation ignored), then an extension only one system uses; otherwise the
  systems that share it. Each answer says why (`header`, `folder`, `extension_unique`, `ambiguous`, `unknown`) and how sure.
  An Xbox ISO in a `PSX` folder is Xbox; an unreadable `.iso` in an `XBOX` folder is Xbox.
- C API `gm_identify_bytes`, `gm_identify_callback`, `gm_identify_fd` and `gm_identity_*`; Kotlin `GameMeta.identify`
  (`SystemIdentity`); `gamemeta system <file>` and `gamemeta_json::identity`.

## [0.8.0]

- WIA images read like RVZ: bzip2, LZMA and LZMA2 groups decode (own bzip2 decoder, `lzma-rust2`), so a WIA gives its `opening.bnr`
  titles and logo, and an LZMA or bzip2 RVZ decodes too.
- A WAD in the backup (`Bk`) layout, or any header the sizes do not place, gives its title id from the TMD found by its shape.
- PSP games (`EBOOT.PBP`, PSP ISO): title, disc id, region, `ICON0.PNG` as the icon (the PNG reader now takes indexed colour),
  `PIC1.PNG` on demand (`ImageKind::Background`), `ICON1.PMF` as bytes.
- PS3 and Vita titles (`sony::read_ps3_title`, `read_vita_title` through a file callback) and Vita `.vpk` files: title, title id,
  region, icon.
- Xbox: a `default.xbe` gives its title name (the UTF-16 name in its certificate) as `Ids::xbox_title`, and `ids::xbox::xbe_certificate` gives
  the title id, name, region and version. An Xbox disc image (`.iso`, XDVDFS, trimmed or a full dump) is walked to its root
  `default.xbe`, so an `.iso` gives `xbox_id` and `xbox_title` too. `GmIdField::XboxTitle` (10), `Ids.xboxTitle` (Kotlin) and `xboxTitle` (JSON).

## [0.7.1]

- Wii channel banners now draw shipped banners: the material flag counts (low nibbles) and the optional blocks after them, a single
  plain `banner.brlan` as the loop, the black/white TEV colours of a material, intensity (I4/I8) textures with alpha.
- `gamemeta wii-banner --icon` and `wii::channel_icon_bin`: the channel icon archive (what the Wii Menu's tile draws).
- `scripts/dolphin/`: bring-your-own-files captures for an optional private reference set, `docs/wii-references.md`.

## [0.7.0]

- Banner export: `banner3ds-export` writes a banner as an animated GIF, an animated WebP or an MP4 (H.264 with AAC or Opus audio),
  from the CPU renderer, on one timeline (intro once, then a loop).
- The banner's jingle (BCWAV: PCM8, PCM16, DSP-ADPCM) is read into 16-bit PCM and can be trimmed and resampled.
- `gamemeta banner3ds --gif|--webp`; export jobs in the wasm binding; "Export as" on a banner card of the website.

## [0.6.0]

- Wii channel banners: layout, animation and a CPU renderer in the core, bit-exact with the original implementation on 113 frames.
- C API, JNI and Kotlin (`WiiBanner`) for them; `gamemeta wii-banner` on the command line.
- Header readers for Game Boy / Color, Game Boy Advance, Nintendo 64, SNES, NES, Genesis / 32X, Master System / Game Gear;
  zip entries; the N64 RetroAchievements hash in any byte order.
- Platform names and `gm_info_version` in the C API; cart header fields as JSON.

## [0.5.1]

- The website: a static page that reads your own files in the browser (WebAssembly, no upload).
- `gamemeta-wasm` binding and `gamemeta-json`, shared by the CLI and the site.
- Kotlin: each class loader gets its own copy of the host library.
- MPL-2.0 licence and notices on every source file.

## [0.5.0]

- `banner3ds-soft` (CPU renderer, `no_std`) and `banner3ds-gles` (OpenGL ES 3.0 / WebGL 2 over a caller-filled function table).
- `gm_render_soft`, `gm_render_frames`, `gm_gles_*` in the C API; `BannerRenderer` and `GlesBanner` in Kotlin.
- `gamemeta render <file> -o banner.png`.

## [0.4.0]

- The `ids` readers: ISO 9660 and PlayStation serials, `.cue`, PSP `PARAM.SFO`, GameCube/Wii game ids, CHD SHA-1, zip CRC-32,
  NSP, XBE, RetroAchievements hashes.
- `gm_ids_*`, `gm_ra_hasher_*`, `gm_disc_id_*` in the C API; `readIds`, `RaHasher` and `discId` in Kotlin; `gamemeta ids`.

## [0.3.0]

- `banner3ds-scene`: CBMD/CGFX banners to a plain scene (models, materials, textures, skeleton, cameras, lights, animations).
- `gm_scene_*` in the C API; `readBannerScene` in Kotlin; `gamemeta scene`.

## [0.2.0]

- Wii U: `meta.xml`, TGA and ZArchive (`.wua`) readers; the file-callback C API.
- GameCube and Wii discs (ISO, WBFS, WIA, RVZ, CISO, GCZ), RVZ `opening.bnr`, WAD.
- Nintendo DS / DSi ROMs: banner, animated icon, zip.

## [0.1.0]

- The Nintendo 3DS reader in `gamemeta-core`: titles in 12 languages, publisher, icons, ids, regions, ratings.
- The C API (`gamemeta.h`, cbindgen) and the JNI library with the Kotlin API (`gamemeta.GameMeta`).
- `scripts/release`: the Android AAR (arm64-v8a, armeabi-v7a, x86_64, x86), the desktop host jar, header and checksums.
- `gamemeta` command-line tool (JSON dump).
