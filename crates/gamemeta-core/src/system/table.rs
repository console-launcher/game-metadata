// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The systems and what names them: one row each, with the id, the name, the folder names that stand for it and the file
//! extensions its games use. The enum, [`System::ALL`] and every lookup come from this one table.

macro_rules! systems {
    ($( $variant:ident, $id:literal, $name:literal, [$($alias:literal),*], [$($ext:literal),*], [$($also:literal),*]; )+) => {
        /// A game system (console, handheld, computer or arcade platform) a game file can belong to. The id is the short name
        /// a launcher keys the system by (`psx`, `xbox`, `3ds`).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        #[non_exhaustive]
        #[allow(missing_docs)]
        pub enum System {
            $($variant,)+
        }

        impl System {
            /// Every system, in table order.
            pub const ALL: &'static [System] = &[$(System::$variant,)+];

            pub(super) fn row(self) -> &'static Row {
                match self {
                    $(System::$variant => {
                        const ROW: Row = Row {
                            id: $id,
                            name: $name,
                            aliases: &[$($alias),*],
                            extensions: &[$($ext),*],
                            also: &[$($also),*],
                        };
                        &ROW
                    })+
                }
            }
        }
    };
}

/// One row of the table.
pub(super) struct Row {
    pub id: &'static str,
    pub name: &'static str,
    /// Folder names that stand for the system besides its id and name (compared with case and punctuation ignored).
    pub aliases: &'static [&'static str],
    /// Extensions that point at this system; one that no other system lists is unique to it.
    pub extensions: &'static [&'static str],
    /// Extensions a folder named for the system may hold without the extension pointing at it (a cartridge `.bin`).
    pub also: &'static [&'static str],
}

// variant, id, name, folder aliases, extensions, extra extensions held in the system's folder
systems! {
    Nes, "nes", "Nintendo Entertainment System", ["famicom", "fc", "nintendones"], ["nes", "unf", "unif", "nsf"], ["bin"];
    Fds, "fds", "Famicom Disk System", ["famicomdisk"], ["fds", "qd"], [];
    Snes, "snes", "Super Nintendo", ["sfc", "superfamicom", "supernintendo", "supernintendoentertainmentsystem", "nintendosnes"],
        ["sfc", "smc", "swc", "fig", "bs", "bsx", "gd3", "gd7", "dx2"], ["bin"];
    N64, "n64", "Nintendo 64", ["nintendo64"], ["n64", "z64", "v64", "u1", "ndd"], ["bin"];
    Gb, "gb", "Game Boy", ["gameboy", "nintendogameboy"], ["gb", "dmg", "sgb", "gbs"], ["bin", "gbc"];
    Gbc, "gbc", "Game Boy Color", ["gameboycolor", "nintendogameboycolor"], ["gbc", "cgb"], ["bin", "gb"];
    Gba, "gba", "Game Boy Advance", ["gameboyadvance", "nintendogameboyadvance"], ["gba", "agb"], ["bin"];
    VirtualBoy, "virtualboy", "Virtual Boy", ["vb", "nintendovirtualboy"], ["vb", "vboy"], ["bin"];
    PokemonMini, "pokemini", "Pokemon Mini", ["nintendopokemonmini"], ["min"], [];
    Nds, "nds", "Nintendo DS", ["ds", "nintendods"], ["nds", "srl", "ids"], ["bin"];
    Ndsi, "ndsi", "Nintendo DSi", ["dsi", "nintendodsi"], ["dsi"], ["nds", "srl", "ids", "bin"];
    ThreeDs, "3ds", "Nintendo 3DS", ["n3ds", "nintendo3ds"], ["3ds", "3dsx", "cci", "cia", "cxi", "app", "z3dsx", "zcci", "zcxi", "zcia"], [];
    GameCube, "gc", "GameCube", ["ngc", "nintendogamecube", "gamecube"], ["gcm", "tgc", "iso", "ciso", "gcz", "rvz", "wia"], ["dol"];
    Wii, "wii", "Wii", ["nintendowii"], ["iso", "ciso", "gcz", "rvz", "wia", "wbfs", "wad"], ["dol"];
    WiiU, "wiiu", "Wii U", ["nintendowiiu"], ["rpx", "wua", "wud", "wux"], [];
    Switch, "switch", "Nintendo Switch", ["ns", "nintendoswitch"], ["nsp", "xci", "nca", "nro", "nso", "nsz", "xcz"], [];
    MegaDrive, "genesis", "Sega Genesis", ["megadrive", "md", "segamegadrive", "segagenesis"], ["md", "gen", "smd", "68k"], ["bin"];
    Sega32x, "sega32x", "Sega 32X", ["32x"], ["32x"], ["bin", "md", "smd"];
    MasterSystem, "master", "Sega Master System", ["mastersystem", "sms", "segamastersystem"], ["sms"], ["bin"];
    GameGear, "gamegear", "Sega Game Gear", ["gg", "segagamegear"], ["gg"], ["bin"];
    Sg1000, "sg1000", "Sega SG-1000", ["segasg1000"], ["sg"], ["bin"];
    SegaCd, "segacd", "Sega CD", ["megacd", "mcd"], ["bin", "cue", "iso", "chd"], [];
    Saturn, "saturn", "Sega Saturn", ["segasaturn"], ["bin", "cue", "iso", "chd", "ccd", "mds", "toc"], [];
    Dreamcast, "dreamcast", "Sega Dreamcast", ["dc", "segadreamcast"], ["gdi", "cdi", "chd", "cue", "bin"], [];
    Naomi, "naomi", "Sega Naomi", [], ["dat", "lst"], [];
    Atomiswave, "atomiswave", "Atomiswave", [], [], [];
    Model3, "model3", "Sega Model 3", ["segamodel3"], [], [];
    Psx, "psx", "PlayStation", ["ps1", "psone", "playstation1", "sonyplaystation"],
        ["bin", "cue", "iso", "img", "chd", "ecm", "mdf", "mds", "ccd", "toc", "pbp", "cbn", "psexe", "psf"], [];
    Ps2, "ps2", "PlayStation 2", ["playstation2", "sonyplaystation2"],
        ["bin", "iso", "img", "chd", "cso", "zso", "isz", "mdf", "nrg", "irx"], [];
    Ps3, "ps3", "PlayStation 3", ["playstation3", "sonyplaystation3"], [], [];
    Psp, "psp", "PlayStation Portable", ["sonypsp"], ["iso", "cso", "pbp", "chd", "prx"], [];
    Vita, "vita", "PlayStation Vita", ["psvita", "sonypsvita"], ["vpk"], [];
    Xbox, "xbox", "Xbox", ["microsoftxbox", "originalxbox"], ["xiso", "xbe", "iso"], [];
    Xbox360, "xbox360", "Xbox 360", ["x360", "microsoftxbox360"], ["xex", "xbla", "zar", "x360url", "iso"], [];
    ThreeDo, "3do", "3DO", ["panasonic3do"], ["iso", "cue", "chd"], [];
    CdI, "cdi", "Philips CD-i", ["philipscdi"], ["iso", "cue", "chd"], [];
    TurboGrafx16, "tg16", "TurboGrafx-16", ["pcengine", "pce", "turbografx"], ["pce"], ["sgx"];
    SuperGrafx, "supergrafx", "SuperGrafx", ["sgx", "pcenginesupergrafx"], ["sgx"], ["pce"];
    TurboGrafxCd, "tgcd", "TurboGrafx-CD", ["pcenginecd", "pcecd", "turbografxcd"], ["cue", "chd", "ccd", "toc", "iso"], [];
    PcFx, "pcfx", "NEC PC-FX", ["necpcfx"], ["cue", "chd", "ccd", "toc"], [];
    NeoGeo, "neogeo", "Neo Geo", [], ["neo"], [];
    NeoGeoCd, "neogeocd", "Neo Geo CD", [], ["chd", "cue"], [];
    NeoGeoPocket, "ngp", "Neo Geo Pocket", ["neogeopocket"], ["ngp"], ["ngc"];
    NeoGeoPocketColor, "ngpc", "Neo Geo Pocket Color", ["neogeopocketcolor"], ["ngc", "ngpc"], ["ngp"];
    WonderSwan, "ws", "WonderSwan", [], ["ws", "pc2"], ["wsc"];
    WonderSwanColor, "wsc", "WonderSwan Color", [], ["wsc"], ["ws", "pc2"];
    Atari2600, "atari2600", "Atari 2600", ["2600"], ["a26"], ["bin"];
    Atari5200, "atari5200", "Atari 5200", ["5200"], ["a52", "atr", "atx", "car", "cas", "xex", "xfd"], ["bin", "rom"];
    Atari7800, "atari7800", "Atari 7800", ["7800"], ["a78"], ["bin"];
    Jaguar, "jaguar", "Atari Jaguar", ["atarijaguar"], ["j64", "jag", "abs", "cof", "prg"], ["bin", "rom"];
    Lynx, "lynx", "Atari Lynx", ["atarilynx"], ["lnx"], ["o"];
    AtariSt, "atarist", "Atari ST", ["st"], ["st", "stx", "msa", "dim", "ipf"], [];
    ColecoVision, "coleco", "ColecoVision", ["colecovision"], ["col", "cv"], ["bin", "rom"];
    Intellivision, "intellivision", "Intellivision", [], ["int"], ["bin", "rom"];
    Vectrex, "vectrex", "Vectrex", [], ["vec"], ["bin"];
    Odyssey2, "odyssey2", "Magnavox Odyssey 2", ["videopac", "magnavoxodyssey2"], [], ["bin"];
    ChannelF, "channelf", "Fairchild Channel F", ["fairchildchannelf"], ["chf"], ["bin"];
    Supervision, "supervision", "Watara Supervision", ["watarasupervision"], ["sv"], ["bin"];
    Uzebox, "uzebox", "Uzebox", [], ["uze"], [];
    C64, "c64", "Commodore 64", [], ["crt", "d64", "d71", "d81", "d80", "d82", "g64", "nib", "p00", "prg", "t64", "tap", "tcrt", "x64", "vsf"], [];
    Vic20, "vic20", "VIC-20", ["commodorevic20"], ["crt", "d64", "d71", "d81", "g64", "nib", "p00", "prg", "t64", "tap", "x64", "vsf", "20", "40", "60", "a0", "b0"], [];
    Plus4, "plus4", "Commodore Plus4", ["commodoreplus4"], ["crt", "d64", "d71", "d81", "g64", "nib", "p00", "prg", "t64", "tap", "x64", "vsf"], [];
    Pet, "pet", "Commodore PET", ["commodorepet"], ["crt", "d64", "d71", "d81", "g64", "nib", "p00", "prg", "t64", "tap", "x64", "vsf"], [];
    Amiga, "amiga", "Commodore Amiga", ["commodoreamiga"], ["adf", "adz", "dms", "hdf", "hdz", "ipf", "lha", "uae", "rp9", "fdi", "slave"], ["iso", "cue", "chd"];
    Msx, "msx", "MSX", [], ["mx1", "mx2", "dsk", "cas"], ["rom", "col"];
    AmstradCpc, "cpc", "Amstrad CPC", ["amstradcpc"], ["cdt", "cpr", "dsk", "kcr", "sna", "tap", "voc"], [];
    ZxSpectrum, "zxspectrum", "ZX Spectrum", ["spectrum"], ["z80", "tzx", "rzx", "scl", "trd", "tap", "dsk"], [];
    Zx81, "zx81", "ZX 81", [], ["t81", "p"], [];
    Dos, "dos", "DOS", ["msdos"], ["dosz"], ["exe", "com", "bat", "conf", "img", "ima", "iso", "cue", "vhd"];
    Pc98, "pc98", "NEC PC-98", ["necpc98", "pc9801"], ["d98", "98d", "hdi", "hdm", "nhd", "fdd", "hdn", "thd", "tfd", "xdf", "fdi", "dup", "2hd", "d88"], ["hdd", "cue"];
    Pc88, "pc88", "NEC PC-88", ["necpc88", "pc8801"], ["u88", "d88"], [];
    X68000, "x68000", "Sharp X68000", ["sharpx68000"], ["dim", "xdf", "hdf", "2hd", "d88", "88d", "dup", "hdm"], ["img"];
    X1, "x1", "Sharp X1", ["sharpx1"], ["d88", "2hd", "88d", "dim", "dup", "hdm", "xdf"], [];
    Pico8, "pico8", "PICO-8", [], ["p8"], ["png"];
    Tic80, "tic80", "TIC-80", [], ["tic"], [];
    Wasm4, "wasm4", "WASM-4", [], ["wasm"], [];
    LowResNx, "lowresnx", "LowRes NX", [], ["nx"], [];
    Chip8, "chip8", "CHIP-8", [], ["ch8"], [];
    Arduboy, "arduboy", "Arduboy", [], ["arduboy", "hex"], [];
    ScummVm, "scummvm", "ScummVM", [], ["svm", "scummvm"], [];
    Doom, "doom", "DOOM Game Engine", ["doomgameengine"], ["iwad", "pwad", "pk4", "wad"], [];
    Quake, "quake", "Quake", ["quakegameengine"], ["pak"], [];
    RpgMaker, "rpgmaker", "RPG Maker", [], ["ldb", "easyrpg"], [];
    Flash, "flash", "Flash Player", ["flashplayer"], ["swf"], [];
    J2me, "j2me", "Java ME", ["javame"], ["jad", "jam", "jar", "kjx", "sqc"], [];
    PalmOs, "palm", "Palm OS", ["palmos"], ["pdb", "pqa", "prc"], [];
    Mame, "mame", "Arcade (MAME)", ["arcade", "mamearcade"], [], [];
    FbNeo, "fbneo", "Arcade (FinalBurn Neo)", ["finalburnneo", "fba", "fbalpha", "finalburnalpha"], [], [];
    Cps1, "cps1", "CP System I", ["capcomcps1"], [], [];
    Cps2, "cps2", "CP System II", ["capcomcps2"], [], [];
    Cps3, "cps3", "CP System III", ["capcomcps3"], [], [];
}

impl System {
    /// The short id a launcher keys the system by (`psx`, `xbox`, `3ds`, `genesis`).
    pub fn id(self) -> &'static str {
        self.row().id
    }

    /// The display name (`PlayStation 2`).
    pub fn name(self) -> &'static str {
        self.row().name
    }

    /// The system with this id (case-insensitive).
    pub fn from_id(id: &str) -> Option<System> {
        System::ALL.iter().copied().find(|s| s.id().eq_ignore_ascii_case(id))
    }

    /// The extensions (lower case, no dot) that point at this system. A lone extension or one a few systems share.
    pub fn extensions(self) -> &'static [&'static str] {
        self.row().extensions
    }
}
