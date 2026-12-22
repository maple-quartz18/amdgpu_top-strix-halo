//! Strix Halo GPU Metrics 3.0 and optional gfxco4 rt2 snapshot.
use std::{
    fmt,
    fs::File,
    io::{self, Read},
    time::Instant,
};

pub const NAMES: [&str; 7] = [
    "PROCHOT", "SPL", "FPPT", "SPPT", "THM_CORE", "THM_GFX", "THM_SOC",
];

#[derive(Clone, Debug)]
pub struct Halo {
    pub raw: Vec<u8>,
    pub gfx_mw: Option<u32>,
    pub apu_mw: Option<u32>,
    pub c0_percent: [Option<u16>; 16],
    pub dram_read_mb_s: Option<u16>,
    pub dram_write_mb_s: Option<u16>,
    pub cpu_max_mhz: Option<u16>,
    pub gfx_max_mhz: Option<u16>,
    pub alpha_us: Option<u32>,
    pub clock_ns: u64,
    pub counters: [Option<u32>; 7],
    pub changes: [Change; 7],
    pub rt2: Rt2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Invalid,
    Initial,
    Unchanged,
    Delta(u32),
    WrapCandidate(u32),
    Reset,
    BackwardUnknown,
}

#[derive(Clone, Debug)]
pub enum Rt2 {
    Disabled,
    PermissionDenied,
    Unavailable,
    Invalid,
    IoError,
    Sample {
        pm_gfx_mhz: Option<f32>,
        raw_54c: Option<f32>,
        raw_a34: Option<f32>,
        raw_a38: Option<f32>,
        after_metrics_us: u64,
    },
}

impl Halo {
    pub fn parse(raw: &[u8], prev: Option<&Self>) -> Option<Self> {
        if raw.len() != 264 || raw[..4] != [8, 1, 3, 0] {
            return None;
        }
        let word = |off| u32::from_le_bytes(raw[off..off + 4].try_into().unwrap());
        let half = |off| {
            let value = u16::from_le_bytes(raw[off..off + 2].try_into().unwrap());
            (value != u16::MAX).then_some(value)
        };
        let valid = |off| {
            let value = word(off);
            (value != u32::MAX).then_some(value)
        };
        let clock_ns = u64::from_le_bytes(raw[104..112].try_into().unwrap());
        let counters = std::array::from_fn(|i| valid(228 + i * 4));
        let changes = std::array::from_fn(|i| {
            let Some(now) = counters[i] else {
                return Change::Invalid;
            };
            let Some(prev) = prev else {
                return Change::Initial;
            };
            let Some(before) = prev.counters[i] else {
                return Change::Initial;
            };
            if clock_ns < prev.clock_ns {
                return Change::Reset;
            }
            if now == before {
                return Change::Unchanged;
            }
            if now > before {
                return Change::Delta(now - before);
            }
            if now == 0 {
                return Change::Reset;
            }
            if before >= 0xf000_0000 && now <= 0x0fff_ffff {
                return Change::WrapCandidate(now.wrapping_sub(before));
            }
            Change::BackwardUnknown
        });
        Some(Self {
            raw: raw.to_vec(),
            gfx_mw: valid(124),
            apu_mw: valid(120),
            c0_percent: std::array::from_fn(|i| half(62 + 2 * i).filter(|v| *v <= 100)),
            dram_read_mb_s: half(94),
            dram_write_mb_s: half(96),
            cpu_max_mhz: half(222),
            gfx_max_mhz: half(224),
            alpha_us: valid(256),
            clock_ns,
            counters,
            changes,
            rt2: Rt2::Disabled,
        })
    }

    pub fn collect(raw: &[u8], prev: Option<&Self>, device: &std::path::Path) -> Option<Self> {
        let mut data = Self::parse(raw, prev)?;
        if std::env::var_os("AMDGPU_TOP_RT2").is_some_and(|v| v == "1")
            && std::fs::read_to_string(device.join("device")).is_ok_and(|id| id.trim() == "0x1586")
        {
            data.rt2 = read_rt2(Instant::now());
        }
        Some(data)
    }
}

fn read_rt2(start: Instant) -> Rt2 {
    let read = || -> io::Result<Rt2> {
        let version = std::fs::read("/sys/kernel/ryzen_smu_drv/pm_table_version")?;
        if version != 0x64020cu32.to_le_bytes() {
            return Ok(Rt2::Invalid);
        }
        let mut raw = Vec::with_capacity(4137);
        File::open("/dev/ryzen_smu_pm_snapshot")?
            .take(4137)
            .read_to_end(&mut raw)?;
        if raw.len() != 4136 || raw.iter().all(|v| *v == raw[0]) {
            return Ok(Rt2::Invalid);
        }
        let field = |off| {
            let value = f32::from_le_bytes(raw[off..off + 4].try_into().unwrap());
            value.is_finite().then_some(value)
        };
        Ok(Rt2::Sample {
            pm_gfx_mhz: field(0x558),
            raw_54c: field(0x54c),
            raw_a34: field(0xa34),
            raw_a38: field(0xa38),
            after_metrics_us: start.elapsed().as_micros().min(u64::MAX as u128) as u64,
        })
    };
    match read() {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Rt2::PermissionDenied,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Rt2::Unavailable,
        Err(_) => Rt2::IoError,
    }
}

impl fmt::Display for Halo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |v: Option<u32>| v.map_or_else(|| "invalid".into(), |v| v.to_string());
        writeln!(f, "Strix Halo GPU Metrics 3.0 · {} bytes", self.raw.len())?;
        writeln!(
            f,
            "GFX {} mW   APU {} mW",
            show(self.gfx_mw),
            show(self.apu_mw)
        )?;
        writeln!(
            f,
            "UMA DRAM read {} / write {} MB/s",
            show(self.dram_read_mb_s.map(u32::from)),
            show(self.dram_write_mb_s.map(u32::from))
        )?;
        writeln!(
            f,
            "CPU max {} MHz   GFX max {} MHz   filter {} µs",
            show(self.cpu_max_mhz.map(u32::from)),
            show(self.gfx_max_mhz.map(u32::from)),
            show(self.alpha_us)
        )?;
        for (row, chunk) in self.c0_percent.chunks(8).enumerate() {
            write!(f, "CPU C0 % ({}–{})", row * 8, row * 8 + 7)?;
            for &v in chunk {
                write!(f, " {:>3}", v.map_or_else(|| "—".into(), |n| n.to_string()))?;
            }
            writeln!(f)?;
        }
        for (i, name) in NAMES.iter().enumerate() {
            writeln!(
                f,
                "{name:<8} raw {:>10}  {:?}",
                show(self.counters[i]),
                self.changes[i]
            )?;
        }
        writeln!(f, "RT2 {:?}", self.rt2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(clock: u64, prochot: u32) -> [u8; 264] {
        let mut bytes = [0; 264];
        bytes[..4].copy_from_slice(&[8, 1, 3, 0]);
        bytes[104..112].copy_from_slice(&clock.to_le_bytes());
        bytes[120..124].copy_from_slice(&80_000u32.to_le_bytes());
        bytes[124..128].copy_from_slice(&32_000u32.to_le_bytes());
        bytes[228..232].copy_from_slice(&prochot.to_le_bytes());
        bytes
    }

    #[test]
    fn independently_reads_gfx_and_apu_and_all_counter_offsets() {
        let mut bytes = frame(1, 10);
        for i in 0..7 {
            bytes[228 + i * 4..232 + i * 4].copy_from_slice(&(10 + i as u32).to_le_bytes());
        }
        let data = Halo::parse(&bytes, None).unwrap();
        assert_eq!(data.gfx_mw, Some(32_000));
        assert_eq!(data.apu_mw, Some(80_000));
        assert_eq!(data.counters, [10, 11, 12, 13, 14, 15, 16].map(Some));
        assert!(Halo::parse(&bytes[..263], None).is_none());
    }

    #[test]
    fn distinguishes_resets_invalid_values_and_wrap_candidates() {
        let old = Halo::parse(&frame(100, u32::MAX - 2), None).unwrap();
        for (clock, raw, expected) in [
            (101, 4, Change::WrapCandidate(7)),
            (101, u32::MAX, Change::Invalid),
            (99, 4, Change::Reset),
            (101, 0, Change::Reset),
            (101, u32::MAX - 1, Change::Delta(1)),
        ] {
            assert_eq!(
                Halo::parse(&frame(clock, raw), Some(&old)).unwrap().changes[0],
                expected
            );
        }
    }
}
