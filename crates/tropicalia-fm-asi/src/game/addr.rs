//! Facts about game build 1.0.2.1: addresses (offsets from the image base) and structure offsets.
//!
//! These were found by reading the running game (memory and disassembly) and are specific to this build. Every place
//! the plugin changes is checked first (the expected bytes or pointers), so another build is refused, never patched.

// ---- the radio object ----

/// Pointer to the radio object.
pub const RADIO_PTR: usize = 0xab5_cdf8;
/// The radio object's vtable (identifies it).
pub const RADIO_VTABLE: usize = 0x61d_a110;
/// Radio object: the wheel's UI table (entries of `UI_ENTRY` bytes) and its entry count (low 16 bits).
pub const R_UI_TABLE: usize = 0x8;
pub const R_UI_COUNT: usize = 0x10;
/// Radio object: station pointer list. The first `R_WHEEL` entries are the stations on the wheel.
pub const R_LIST: usize = 0x40;
pub const R_COUNT: usize = 0x840;
pub const R_WHEEL: usize = 0x964;
/// Radio object: change flag. 1 after a list change, `0x0001_0001` after a UI change: the wheel is rebuilt.
pub const R_CHANGED: usize = 0x978;
/// Radio object: the player's current station (0 out of a vehicle) and the radio-on flag (u8).
pub const R_CURRENT: usize = 0xf60;
pub const R_PLAYER_VEHICLE: usize = 0xf90;
pub const R_ON: usize = 0x1000;

/// `(vehicle, flags, 0) -> radio emitter`: the game's lookup of a vehicle's radio; flag bit 0 = "the player drives",
/// set so a passenger gets the emitter too.
pub const FN_VEHICLE_EMITTER: usize = 0x64_3e10;
/// Emitter: tuned station, and state (u32, 2 = playing; 0 = off, e.g. just got into a parked car).
pub const EM_STATION: usize = 0x1c0;
pub const EM_STATE: usize = 0x38c;
pub const EM_PLAYING: u32 = 2;

/// Sanity ranges of the station list and the wheel.
pub const STATION_COUNT_RANGE: std::ops::Range<u32> = 100..255;
pub const WHEEL_COUNT_RANGE: std::ops::RangeInclusive<u32> = 20..=24;

// ---- stations ----

/// Size of a station object.
pub const ST_SIZE: usize = 0x670;
/// Station: the sound id its streams carry (u16, 0xffff until the game first plays the station).
pub const ST_SOUND_ID: usize = 0x8;
/// Station: its asset record (pointer); asset +8 = the station's name hash.
pub const ST_ASSET: usize = 0x360;
pub const AS_HASH: usize = 0x8;
/// Station pointers that point into the station itself: (field, target offset).
pub const ST_SELF_POINTERS: [(usize, usize); 4] = [(0x0, 0x0), (0x18, 0x20), (0x190, 0x198), (0x268, 0x270)];
/// A copied station is reset to "never played" (no streams, no physical slot): (offset, end) ranges zeroed, then
/// the (offset, value) fields written. Values seen in stations the game has not started yet.
pub const ST_ZERO: [(usize, usize); 5] = [(0x20, 0x120), (0x350, 0x360), (0x368, 0x3a0), (0x3e7, 0x60a), (0x14, 0x18)];
pub const ST_RESET_U64: [(usize, u64); 4] =
    [(0x330, 0xffff_ffff), (0x340, 0x7f), (0x348, 0x7f), (0x3a0, 0xbff0_0000_0000_0000)];
pub const ST_RESET_U32: [(usize, u32); 2] = [(0x338, 0), (0x61c, 0xffff_ffff)];

/// The station asset record: at most this long; it ends where the bytes `10 ?? a0 aa aa` start (after offset 12).
pub const AS_MAX: usize = 0x400;
/// Asset fields: the track list (count at 0x3c, entries from 0x40), references 0x18..0x40, two "none" ids.
pub const AS_TRACK_COUNT: usize = 0x3c;
pub const AS_TRACKS: usize = 0x40;
pub const AS_REFS: std::ops::Range<usize> = 0x18..0x40;
pub const AS_ZERO_U32: usize = 0x38;
/// Asset: an id that is 0xffff_ffff for none (0 is a real id).
pub const AS_NONE_U32: [usize; 2] = [0x14, 0x2c];

/// The station copied for ours: one that is on the wheel in every session and plays music.
pub const TEMPLATE_HASH: u32 = 0xa7e5_57a1;

// ---- the wheel's UI table and text ----

pub const UI_ENTRY: usize = 0x18;
/// UI entry: station hash (u32), text key (u32), icon (pointer).
pub const UI_HASH: usize = 0x0;
pub const UI_TEXT_KEY: usize = 0x4;
pub const UI_ICON: usize = 0x8;
/// A UI row of a station that is never on the wheel in this build: ours takes it over.
pub const UI_DONOR_HASH: u32 = 0xfd09_4486;
/// Text key of that station's name ("The Vault"). Its text object's string pointer is pointed at our label.
pub const NAME_TEXT_KEY: u32 = 0x6c6e_7c4a;
pub const NAME_TEXT_ORIGINAL: &[u8] = b"The Vault\0";
/// Where that key's text entry `{u32 key, u32 0, u64 object}` was on every launch under one runtime; checked, then
/// a scan of private memory if it is not there.
pub const NAME_TEXT_ENTRY_HINT: usize = 0x1a_404d_c7f0;

// ---- audio ----

/// The stream player's vtable, slot 0 = its per-tick frame generator (returns nonzero in the low byte when it
/// produced audio).
pub const VT_STREAM_PLAYER: usize = 0x65f_4e20;
pub const FN_GENERATE: usize = 0x3_4eb0;
/// Pointer to the mixer's output object; +0x28 = its channel buffers, one per slot, `MIX_SLOT_BYTES` apart (256 f32).
pub const MIX_OUT_PTR: usize = 0xa92_3120;
pub const MIX_BUFFERS: usize = 0x28;
pub const MIX_SLOT_BYTES: usize = 0x400;
/// Pointer to the audio engine; +0x1548 = the mixer tick counter (u32, 187.5 per second).
pub const AUDIO_PTR: usize = 0xa92_4088;
pub const AUDIO_TICK: usize = 0x1548;
/// Stream player: its channels' mixer slots (u16 each, 0xffff = unused), the station sound id (u16), the channel
/// count (u16) and its song's headroom (f32 dB; the game plays the stream that much quieter).
pub const SP_SLOTS: usize = 0x08;
pub const SP_SOUND_ID: usize = 0x34;
pub const SP_CHANNELS: usize = 0x78;
pub const SP_HEADROOM: usize = 0xec;

// ---- the wheel icon (textures) ----

/// The game's per-thread static TLS block: its init function and the slot index (u32). Game code called from our
/// threads needs the block, as on the game's own threads.
pub const FN_TLS_INIT: usize = 0x55d_b994;
pub const TLS_INDEX: usize = 0x6e0_8b2c;
/// `(out[64 bytes], texture description, bind flags, 1)`: the D3D description the game derives; word 11 is the
/// memory layout (0x100 = linear rows).
pub const FN_D3D_DESC: usize = 0xc4_b010;
/// `(owner key, description, 1, 2, placement, bind flags, 0, clear, 0, 0) -> texture`: creates a texture over memory
/// given in `placement` (+0x10 address, +0x18 size).
pub const FN_CREATE_TEXTURE: usize = 0x520_4e60;
/// Pointer to the texture slot table (16-byte entries, +0 = texture).
pub const TEXTURE_SLOTS: usize = 0x9c3_e108;
/// `(64-bit asset key) -> registry entry`; the entry's u64 value holds the slot index in its high 16 bits.
pub const FN_ASSET_LOOKUP: usize = 0x4f6_6960;
/// Icon key of the donor station's wheel icon (never shown otherwise): its slot gets our texture.
pub const DONOR_ICON_KEY: u64 = 0x718d_c4e9_1203_7335;
/// Texture -> view (+0x28); view -> descriptor record (+0x18), what the wheel draws.
pub const TEX_VIEW: usize = 0x28;
pub const VIEW_RECORD: usize = 0x18;
/// Texture description: 256x256 R8G8B8A8_UNORM, no swizzle (linear rows).
pub const ICON_DESC: [u8; 16] =
    [0x00, 0x01, 0x00, 0x01, 0x01, 0x00, 0x01, 0x1c, 0x00, 0x00, 0x01, 0x00, 0x40, 0x00, 0x00, 0x00];
/// Bind flags: shader resource.
pub const ICON_BIND: u64 = 8;
pub const ICON_SIDE: usize = 256;
pub const ICON_BYTES: usize = ICON_SIDE * ICON_SIDE * 4;

// ---- in-car dancing ----

/// `(global, query) -> stream`: the radio stream a ped hears (its station for the ped's query, then the station's
/// current stream). The dance code asks it at `DANCE_SITES`.
pub const FN_PED_STREAM: usize = 0x177_5ab0;
pub const FN_STATION_FOR: usize = 0x510_3010;
/// `(station) -> its current stream`; called directly at `DANCE_DIRECT_SITES`.
pub const FN_STATION_STREAM: usize = 0x510_3000;
/// `call FN_PED_STREAM` sites of the dance logic (loop, level, animation choice, "danceable?" checks, beat readers).
pub const DANCE_SITES: [usize; 10] = [
    0x177_5609, 0x177_5912, 0x433_0683, 0x20c_4bdc, 0x20c_4d0c, 0x245_db60, 0x433_081e, 0x433_1a6b, 0x434_2ebf,
    0x43e_2d25,
];
/// `call FN_STATION_STREAM` sites in the dance precondition and the "why not dancing" check.
pub const DANCE_DIRECT_SITES: [usize; 2] = [0xfb_bb52, 0x8d_c1dd];
/// Fields of a stream the dance code reads: vtable (+0x88 = playback time in seconds, f64), state (+0x54, 5 =
/// playing), owner station (+0x78), sections (count +0xac, list +0xb0 of {start ms, end ms, type}; type 3 = dance
/// hard), track-id markers (+0xbc count, +0xc0 list), beat grid (+0xc8/+0xcc counts, +0xd0 list), metadata (+0x2f0;
/// +0x18 bit 0 = danceable), tempo (+0x360 f32 BPM), beat offset (+0x364 f32 s), beats per bar (+0x36c).
pub const DS_STATE: usize = 0x54;
pub const DS_OWNER: usize = 0x78;
pub const DS_SECTION_COUNT: usize = 0xac;
pub const DS_SECTIONS: usize = 0xb0;
pub const DS_MARKERS: usize = 0xc0;
pub const DS_GRID_COUNTS: usize = 0xc8;
pub const DS_GRID: usize = 0xd0;
pub const DS_META: usize = 0x2f0;
pub const DS_BPM: usize = 0x360;
pub const DS_BEAT_OFFSET: usize = 0x364;
pub const DS_BEATS_PER_BAR: usize = 0x36c;
pub const DS_TIME_SLOT: usize = 0x88 / 8;
