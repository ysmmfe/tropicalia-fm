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
