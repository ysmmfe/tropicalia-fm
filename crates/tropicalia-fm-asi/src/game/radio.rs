//! The game's radio object: the station list, the wheel, and what the player's radio plays. Reads are checked.

use super::addr::*;
use super::mem::{follow, read_ptr, read_u16, read_u32};

/// The radio object, once the game has created it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Radio {
    pub image: usize,
    pub obj: usize,
}

impl Radio {
    pub fn find(image: usize) -> Option<Radio> {
        let obj = follow(image + RADIO_PTR)?;
        (read_ptr(obj)? == image + RADIO_VTABLE).then_some(Radio { image, obj })
    }

    pub fn station_count(&self) -> u32 {
        read_u32(self.obj + R_COUNT).unwrap_or(0)
    }

    pub fn wheel_count(&self) -> u32 {
        read_u32(self.obj + R_WHEEL).unwrap_or(0)
    }

    pub fn station(&self, index: usize) -> Option<usize> {
        follow(self.obj + R_LIST + 8 * index)
    }

    /// The list looks like this build's: a plausible station count and wheel size.
    pub fn list_sane(&self) -> bool {
        STATION_COUNT_RANGE.contains(&self.station_count()) && WHEEL_COUNT_RANGE.contains(&self.wheel_count())
    }

    /// (index, station) of the first station in the list with this name hash.
    pub fn find_station(&self, hash: u32) -> Option<(usize, usize)> {
        (0..self.station_count() as usize)
            .filter_map(|i| self.station(i).map(|s| (i, s)))
            .find(|&(_, s)| station_hash(s) == Some(hash))
    }

    /// The wheel's UI table: (address, entries).
    pub fn ui_table(&self) -> Option<(usize, usize)> {
        let t = follow(self.obj + R_UI_TABLE)?;
        let n = read_u32(self.obj + R_UI_COUNT)? as usize & 0xffff;
        Some((t, n))
    }

    /// The UI entry address of the first row with this station hash.
    pub fn ui_row(&self, hash: u32) -> Option<usize> {
        let (t, n) = self.ui_table()?;
        (0..n).map(|i| t + i * UI_ENTRY).find(|&e| read_u32(e + UI_HASH) == Some(hash))
    }

    pub fn radio_on(&self) -> bool {
        super::mem::read::<1>(self.obj + R_ON).is_some_and(|b| b[0] == 1)
    }

    /// The station the player hears on their own radio (driver or passenger, or a scripted radio), if it is on.
    ///
    /// In a vehicle the game's own vehicle -> emitter lookup is asked (with "player drives" set, so passengers count
    /// too); the radio flag alone is not enough, since it is already set when getting into a parked car whose radio
    /// has not started. Out of a vehicle: the game's current station.
    pub fn player_station(&self) -> Option<usize> {
        if !self.radio_on() {
            return None;
        }
        match self.player_vehicle_emitter() {
            Some(em) => (read_u32(em + EM_STATE)? == EM_PLAYING).then(|| follow(em + EM_STATION)).flatten(),
            None => follow(self.obj + R_CURRENT),
        }
    }

    /// The vehicle object the radio holds for the player (null outside a vehicle), for the diagnostic probe.
    pub fn player_vehicle(&self) -> Option<usize> {
        read_ptr(self.obj + R_PLAYER_VEHICLE).filter(|&v| v > 0xffff)
    }

    /// The radio emitter of the vehicle the player is in (driver or passenger), if any.
    pub fn player_vehicle_emitter(&self) -> Option<usize> {
        let v = read_ptr(self.obj + R_PLAYER_VEHICLE).filter(|&v| v > 0xffff)?;
        self.vehicle_emitter(v)
    }

    fn vehicle_emitter(&self, vehicle: usize) -> Option<usize> {
        // SAFETY: the game's own lookup (image + FN_VEHICLE_EMITTER), called with a vehicle pointer the radio object
        // holds; the image was identified as build 1.0.2.1, where this function has this signature. It only reads.
        let f: unsafe extern "system" fn(usize, u32, u32) -> usize =
            unsafe { std::mem::transmute(self.image + FN_VEHICLE_EMITTER) };
        let em = unsafe { f(vehicle, 1, 0) };
        (em > 0xffff).then_some(em)
    }

    /// Ask the game to rebuild the wheel after a change: 1 after a list change, `0x0001_0001` after a UI change.
    pub fn mark_changed(&self, value: u32) {
        // SAFETY: a u32 flag inside the radio object, which the game polls; checked readable above.
        unsafe { super::mem::poke(self.obj + R_CHANGED, value) }
    }
}

/// A station's name hash (from its asset record).
pub fn station_hash(station: usize) -> Option<u32> {
    read_u32(follow(station + ST_ASSET)? + AS_HASH)
}

/// A station's sound id (0xffff = not yet given one).
pub fn sound_id(station: usize) -> Option<u16> {
    read_u16(station + ST_SOUND_ID)
}
