//! Passphrase hashing (key A): Argon2id settings, their floor and ceiling, and calibration.
//!
//! The settings are checked against the floor and the ceiling before any hashing, and the
//! library's defaults are never used (docs/design.md section 9.2).

use std::time::{Duration, Instant};

use argon2::{Algorithm, Argon2, Block, Params, Version};
use zeroize::Zeroizing;

use super::passphrase::Passphrase;
use super::secret::SecretBytes;
use crate::error::{Error, Result};

/// Calibration stops raising the cost once one hash takes this long.
const ENOUGH: Duration = Duration::from_millis(500);
/// A doubling of memory that makes one hash take longer than this is not kept.
const TOO_LONG: Duration = Duration::from_millis(1000);
/// Calibration never asks for more memory than this (1 GiB).
const MAX_CALIBRATED_MEMORY_KIB: u32 = 1_048_576;

/// Argon2id settings: memory in KiB, passes, lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl KdfParams {
    /// The lowest settings ever used: 64 MiB, 3 passes, 4 lanes.
    pub const FLOOR: KdfParams = KdfParams {
        memory_kib: 65_536,
        passes: 3,
        lanes: 4,
    };
    /// The highest settings ever accepted: 4 GiB, 64 passes, 16 lanes.
    pub const CEILING: KdfParams = KdfParams {
        memory_kib: 4_194_304,
        passes: 64,
        lanes: 16,
    };

    /// `Error::KdfOutOfRange` naming the first field, in the order memory, passes, lanes,
    /// that is below the floor or above the ceiling.
    pub fn check(&self) -> Result<()> {
        let (floor, ceiling) = (Self::FLOOR, Self::CEILING);
        for (field, value, min, max) in [
            (
                "memory_kib",
                self.memory_kib,
                floor.memory_kib,
                ceiling.memory_kib,
            ),
            ("passes", self.passes, floor.passes, ceiling.passes),
            ("lanes", self.lanes, floor.lanes, ceiling.lanes),
        ] {
            if !(min..=max).contains(&value) {
                return Err(Error::KdfOutOfRange { field });
            }
        }
        Ok(())
    }
}

/// The settings for this machine: memory raised first, passes second, until one hash
/// takes half a second, never below the floor.
pub fn calibrate() -> Result<KdfParams> {
    let dummy = Passphrase::new("croesus calibration only");
    let salt = [0; 16];
    calibrate_with(memory_cap_kib(physical_memory_kib()), &mut |params| {
        let started = Instant::now();
        derive_key_a(&dummy, &salt, params)?;
        Ok(started.elapsed())
    })
}

/// Key A: the settings are checked first, then Argon2id (version 0x13) gives 32 bytes.
///
/// The memory blocks belong to the core, not the library, so that they are wiped once the hash
/// is done: `Zeroizing` over the `Vec` wipes every block and the spare capacity (note 0010).
pub(crate) fn derive_key_a(
    p: &Passphrase,
    salt: &[u8; 16],
    params: &KdfParams,
) -> Result<SecretBytes<32>> {
    params.check()?;
    let settings = Params::new(params.memory_kib, params.passes, params.lanes, Some(32))
        .map_err(|_| Error::KdfFailed)?;
    let block_count = settings.block_count();
    let mut blocks = Zeroizing::new(Vec::<Block>::new());
    blocks
        .try_reserve_exact(block_count)
        .map_err(|_| Error::KdfFailed)?;
    blocks.resize(block_count, Block::new());
    let mut out = Zeroizing::new([0; 32]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, settings)
        .hash_password_into_with_memory(p.expose(), salt, &mut out[..], &mut blocks[..])
        .map_err(|_| Error::KdfFailed)?;
    SecretBytes::from_slice(&out[..]).ok_or(Error::KdfFailed)
}

/// The machine's physical memory in KiB, or `None` if the system does not say.
#[allow(unsafe_code)]
pub(crate) fn physical_memory_kib() -> Option<u64> {
    // SAFETY: sysconf takes no pointer and has no precondition; a name it does not know gives -1.
    let (pages, page_size) = unsafe {
        (
            libc::sysconf(libc::_SC_PHYS_PAGES),
            libc::sysconf(libc::_SC_PAGESIZE),
        )
    };
    if pages <= 0 || page_size <= 0 {
        return None;
    }
    let bytes = u64::try_from(pages)
        .ok()?
        .checked_mul(u64::try_from(page_size).ok()?)?;
    Some(bytes / 1024)
}

/// The most memory calibration may ask for: an eighth of the machine, at most 1 GiB,
/// never below the floor. Unknown memory gives the floor.
pub(crate) fn memory_cap_kib(physical_kib: Option<u64>) -> u32 {
    let Some(physical) = physical_kib else {
        return KdfParams::FLOOR.memory_kib;
    };
    let eighth = physical / 8;
    let cap = u32::try_from(eighth.min(u64::from(MAX_CALIBRATED_MEMORY_KIB)))
        .unwrap_or(MAX_CALIBRATED_MEMORY_KIB);
    cap.max(KdfParams::FLOOR.memory_kib)
}

/// Calibration with the timing passed in. From the floor: double the memory while a hash
/// takes less than half a second and the doubled memory fits under `cap_kib`, keeping a
/// doubling only if it takes at most a second; then add passes while a hash still takes
/// less than half a second, up to the ceiling's passes.
pub(crate) fn calibrate_with(
    cap_kib: u32,
    measure: &mut dyn FnMut(&KdfParams) -> Result<Duration>,
) -> Result<KdfParams> {
    let mut p = KdfParams::FLOOR;
    let mut t = measure(&p)?;
    while t < ENOUGH && u64::from(p.memory_kib) * 2 <= u64::from(cap_kib) {
        let q = KdfParams {
            memory_kib: p.memory_kib * 2,
            ..p
        };
        let tq = measure(&q)?;
        if tq > TOO_LONG {
            break;
        }
        (p, t) = (q, tq);
    }
    while t < ENOUGH && p.passes < KdfParams::CEILING.passes {
        p.passes += 1;
        t = measure(&p)?;
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::secret::to_hex;
    use crate::vault::testkit::{P1, seq};

    #[test]
    fn key_a_known_answer() {
        assert_eq!(
            to_hex(
                derive_key_a(&Passphrase::new(P1), &seq(0x10), &KdfParams::FLOOR)
                    .unwrap()
                    .expose()
            ),
            "342d29cfd10c3e96f53760475b325fac1e179a6253deff9fec5f514d4be0bcf0"
        );
    }

    #[test]
    fn out_of_range_is_refused_before_any_hashing() {
        let f = KdfParams::FLOOR;
        for (p, field) in [
            (
                KdfParams {
                    memory_kib: 65_535,
                    ..f
                },
                "memory_kib",
            ),
            (KdfParams { passes: 2, ..f }, "passes"),
            (KdfParams { lanes: 3, ..f }, "lanes"),
            (
                KdfParams {
                    memory_kib: 4_194_305,
                    ..f
                },
                "memory_kib",
            ),
            (KdfParams { passes: 65, ..f }, "passes"),
            (KdfParams { lanes: 17, ..f }, "lanes"),
            (
                KdfParams {
                    memory_kib: u32::MAX,
                    passes: u32::MAX,
                    lanes: 4,
                },
                "memory_kib",
            ),
        ] {
            let started = std::time::Instant::now();
            assert!(
                matches!(derive_key_a(&Passphrase::new(P1), &seq(0x10), &p), Err(Error::KdfOutOfRange { field: got }) if got == field)
            );
            assert!(started.elapsed() < std::time::Duration::from_millis(50));
        }
        KdfParams::FLOOR.check().unwrap();
        KdfParams::CEILING.check().unwrap();
    }

    #[test]
    fn memory_cap() {
        assert_eq!(memory_cap_kib(Some(16_473_332)), 1_048_576);
        assert_eq!(memory_cap_kib(Some(4_194_304)), 524_288);
        assert_eq!(memory_cap_kib(Some(262_144)), 65_536);
        assert_eq!(memory_cap_kib(None), 65_536);
    }

    #[test]
    fn calibration_raises_memory_first_then_passes() {
        // An invented machine: the floor takes 150 ms.
        let ms = |p: &KdfParams| 150 * (p.memory_kib as u64 / 65_536) * p.passes as u64 / 3;
        let run = |cap, f: &dyn Fn(&KdfParams) -> u64| {
            calibrate_with(cap, &mut |p| Ok(std::time::Duration::from_millis(f(p)))).unwrap()
        };
        // 150, 300, 600 ms
        assert_eq!(
            run(1_048_576, &ms),
            KdfParams {
                memory_kib: 262_144,
                passes: 3,
                lanes: 4
            }
        );
        // 150, 300, then passes 4 (400 ms), 5 (500 ms)
        assert_eq!(
            run(131_072, &ms),
            KdfParams {
                memory_kib: 131_072,
                passes: 5,
                lanes: 4
            }
        );
        assert_eq!(
            run(1_048_576, &|p| if p.memory_kib > 65_536 {
                1300
            } else {
                150 * p.passes as u64
            }),
            KdfParams {
                memory_kib: 65_536,
                passes: 4,
                lanes: 4
            }
        );
        assert_eq!(run(1_048_576, &|_| 700), KdfParams::FLOOR);
    }

    #[test]
    fn real_calibration_stays_between_floor_and_ceiling() {
        calibrate().unwrap().check().unwrap();
    }

    // Holds only when the libraries' `zeroize` features are on (note 0010): the memory blocks
    // `derive_key_a` owns and wipes, and the BLAKE2b state that holds the first hash of the
    // passphrase.
    #[test]
    fn hashing_state_is_wiped() {
        fn wipeable<T: zeroize::Zeroize>() {}
        fn wiped<T: zeroize::ZeroizeOnDrop>() {}
        wipeable::<argon2::Block>();
        wiped::<blake2::Blake2bVarCore>();
    }
}
