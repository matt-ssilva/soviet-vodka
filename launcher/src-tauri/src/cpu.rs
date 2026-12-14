//! Check the runtime's CPU baseline before executing it, including System's
//! automatic profile query. Custom builds may target a different baseline.
//!
//! soviet-vodka builds `vodka.exe` for Intel Ivy Bridge (Core i7-3770) and
//! marks it `VODKA-CPU:ivybridge;`. A build made for x86-64-v3, as upstream
//! VODKA ships, carries `VODKA-CPU:x86-64-v3;` and is checked against that.
use std::io::{self, Read};
use std::path::Path;

/// A CPU baseline a build can be made for, and the marker it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Baseline {
    IvyBridge,
    V3,
}

impl Baseline {
    const ALL: [Baseline; 2] = [Baseline::IvyBridge, Baseline::V3];

    fn marker(self) -> &'static [u8] {
        match self {
            Baseline::IvyBridge => b"VODKA-CPU:ivybridge;",
            Baseline::V3 => b"VODKA-CPU:x86-64-v3;",
        }
    }

    /// The features `rustc --print cfg -C target-cpu=...` turns on over the
    /// x64 baseline that a build relies on. Rust checks usable AVX state,
    /// including operating system support.
    #[cfg(target_arch = "x86_64")]
    fn unavailable(self) -> Vec<&'static str> {
        macro_rules! detect {
            ($($feature:tt),+) => {
                vec![$(($feature, std::is_x86_feature_detected!($feature))),+]
            };
        }
        let features = match self {
            Baseline::IvyBridge => detect!(
                "avx",
                "f16c",
                "xsave",
                "sse3",
                "ssse3",
                "sse4.1",
                "sse4.2",
                "popcnt",
                "pclmulqdq",
                "cmpxchg16b"
            ),
            Baseline::V3 => detect!(
                "avx2",
                "avx",
                "bmi1",
                "bmi2",
                "f16c",
                "fma",
                "lzcnt",
                "movbe",
                "xsave",
                "sse3",
                "ssse3",
                "sse4.1",
                "sse4.2",
                "popcnt",
                "cmpxchg16b"
            ),
        };
        features
            .into_iter()
            .filter_map(|(name, present)| (!present).then_some(name))
            .collect()
    }

    #[cfg(not(target_arch = "x86_64"))]
    fn unavailable(self) -> Vec<&'static str> {
        // A translated Windows x64 process may expose different capabilities.
        Vec::new()
    }

    fn message(self, missing: &[&str]) -> String {
        let missing = missing.join(", ").to_ascii_uppercase();
        match self {
            Baseline::IvyBridge => format!(
                "This build needs an Intel Ivy Bridge class CPU (AVX). Unavailable features: {missing}."
            ),
            Baseline::V3 => {
                format!("This build needs an x86-64-v3 CPU. Unavailable features: {missing}.")
            }
        }
    }
}

/// The baseline whose marker the executable carries, if any. The strictest
/// one wins when, oddly, both are present.
fn marked(mut reader: impl Read) -> io::Result<Option<Baseline>> {
    // Keep the tail of every read so even a split marker can be recognized.
    let longest = Baseline::ALL
        .iter()
        .map(|b| b.marker().len())
        .max()
        .unwrap_or(1);
    let mut buf = vec![0; 64 * 1024];
    let mut carry = 0;
    let mut found = None;
    loop {
        let n = reader.read(&mut buf[carry..])?;
        if n == 0 {
            return Ok(found);
        }
        let end = carry + n;
        for baseline in Baseline::ALL {
            let marker = baseline.marker();
            if buf[..end].windows(marker.len()).any(|bytes| bytes == marker) {
                if baseline == Baseline::V3 {
                    return Ok(Some(Baseline::V3));
                }
                found = Some(baseline);
            }
        }
        carry = end.min(longest - 1);
        buf.copy_within(end - carry..end, 0);
    }
}

fn check(
    unavailable: impl Fn(Baseline) -> Vec<&'static str>,
    inspect: impl FnOnce() -> io::Result<Option<Baseline>>,
) -> Option<String> {
    // Skip disk access on CPUs that have every feature of every baseline. A
    // missing or unreadable executable should surface the existing path
    // error, never a speculated CPU failure.
    if Baseline::ALL.iter().all(|&b| unavailable(b).is_empty()) {
        return None;
    }
    let baseline = inspect().ok().flatten()?;
    let missing = unavailable(baseline);
    (!missing.is_empty()).then(|| baseline.message(&missing))
}

pub fn incompatibility(exe: &Path) -> Option<String> {
    check(Baseline::unavailable, || marked(std::fs::File::open(exe)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Ivy Bridge CPU: AVX, but none of x86-64-v3's additions.
    fn ivy(baseline: Baseline) -> Vec<&'static str> {
        match baseline {
            Baseline::IvyBridge => vec![],
            Baseline::V3 => vec!["avx2", "bmi1", "bmi2", "fma", "lzcnt", "movbe"],
        }
    }

    /// A Sandy Bridge CPU: AVX without F16C.
    fn sandy(baseline: Baseline) -> Vec<&'static str> {
        match baseline {
            Baseline::IvyBridge => vec!["f16c"],
            Baseline::V3 => vec!["avx2", "bmi1", "f16c"],
        }
    }

    #[test]
    fn ivy_bridge_runs_ivy_bridge_builds_only() {
        let ivy_marker = Baseline::IvyBridge.marker();
        let v3_marker = Baseline::V3.marker();
        assert!(check(ivy, || marked(ivy_marker)).is_none());
        assert_eq!(
            check(ivy, || marked(v3_marker)).as_deref(),
            Some(
                "This build needs an x86-64-v3 CPU. Unavailable features: AVX2, BMI1, BMI2, FMA, LZCNT, MOVBE."
            )
        );
        assert_eq!(
            check(sandy, || marked(ivy_marker)).as_deref(),
            Some(
                "This build needs an Intel Ivy Bridge class CPU (AVX). Unavailable features: F16C."
            )
        );
        assert!(check(ivy, || marked(&b"VODKA-CPU:x86-64-v2;"[..])).is_none());
        assert!(check(ivy, || Err(io::ErrorKind::PermissionDenied.into())).is_none());
        assert!(check(|_| vec![], || panic!("checked a supported CPU")).is_none());
    }

    #[test]
    fn recognizes_markers_crossing_a_read_boundary() {
        for baseline in Baseline::ALL {
            let mut bytes = vec![0; 64 * 1024 - 4];
            bytes.extend_from_slice(baseline.marker());
            assert_eq!(marked(bytes.as_slice()).unwrap(), Some(baseline));
            bytes.pop();
            assert_eq!(marked(bytes.as_slice()).unwrap(), None);
        }
    }

    #[test]
    fn the_stricter_marker_wins() {
        let mut bytes = Baseline::IvyBridge.marker().to_vec();
        bytes.extend_from_slice(Baseline::V3.marker());
        assert_eq!(marked(bytes.as_slice()).unwrap(), Some(Baseline::V3));
    }
}
