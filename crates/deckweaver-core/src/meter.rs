//! How a level meter moves.
//!
//! PipeWeaver and the PulseAudio monitors both report ten levels a second. Drawn as they come, a
//! meter jumps; here it rises quickly, falls evenly and leaves its peak standing for a moment.

/// Segments a meter is drawn with, which is also the finest change worth a new frame.
pub const METER_SEGMENTS: u8 = 30;

/// Share of the way to a higher level covered per frame.
const RISE: f32 = 0.6;
/// Points lost per frame, so full scale empties in about two thirds of a second.
const FALL: u8 = 5;
/// Frames the peak stands still before it falls too.
const PEAK_HOLD: u8 = 30;
const PEAK_FALL: u8 = 2;

/// Segments lit at a level of 0-100. Anything audible lights at least one.
pub fn segments_lit(level: u8) -> u8 {
    (level.min(100) as u16 * METER_SEGMENTS as u16).div_ceil(100) as u8
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meter {
    pub level: u8,
    pub peak: u8,
    held: u8,
}

impl Meter {
    /// Move one frame towards the `reported` level.
    pub fn advance(&mut self, reported: u8) {
        self.level = if reported > self.level {
            self.level + ((reported - self.level) as f32 * RISE).ceil() as u8
        } else {
            reported.max(self.level.saturating_sub(FALL))
        };

        if self.level >= self.peak {
            self.peak = self.level;
            self.held = 0;
        } else if self.held < PEAK_HOLD {
            self.held += 1;
        } else {
            self.peak = self.level.max(self.peak.saturating_sub(PEAK_FALL));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rises_fast_falls_slowly_and_settles() {
        let mut meter = Meter::default();
        for _ in 0..6 {
            meter.advance(80);
        }
        assert_eq!((meter.level, meter.peak), (80, 80));

        meter.advance(0);
        assert_eq!((meter.level, meter.peak), (75, 80), "the peak stays behind");

        for _ in 0..100 {
            meter.advance(0);
        }
        assert_eq!((meter.level, meter.peak), (0, 0));
        let settled = meter;
        meter.advance(0);
        assert_eq!(
            meter, settled,
            "silence stops changing, so nothing is redrawn"
        );
    }

    #[test]
    fn segments_cover_the_whole_range() {
        assert_eq!(segments_lit(0), 0);
        assert_eq!(segments_lit(1), 1);
        assert_eq!(segments_lit(100), METER_SEGMENTS);
        assert_eq!(segments_lit(255), METER_SEGMENTS);
    }
}
