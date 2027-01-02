//! Readings that Windows keeps in its performance counters: the graphics card and temperatures.

use crate::control::wide;
use windows_sys::Win32::System::Performance::*;

pub struct Sensors {
    query: PDH_HQUERY,
    graphics: Option<PDH_HCOUNTER>,
    heat: Option<PDH_HCOUNTER>,
}

// SAFETY: the handles are not tied to a thread, and only one thread has them.
unsafe impl Send for Sensors {}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Reading {
    /// Percent of the busiest part of the graphics card.
    pub graphics: Option<f32>,
    /// Degrees Celsius of the warmest place that the PC reports.
    pub heat: Option<f32>,
}

impl Sensors {
    pub fn open() -> Option<Self> {
        let mut query = std::ptr::null_mut();
        // SAFETY: `query` is a place for the result.
        if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: &str| {
            let mut counter = std::ptr::null_mut();
            // SAFETY: the query is open, and the path ends with zero.
            let error =
                unsafe { PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut counter) };
            (error == 0).then_some(counter)
        };
        let graphics = add(r"\GPU Engine(*)\Utilization Percentage");
        let heat = add(r"\Thermal Zone Information(*)\Temperature");
        // SAFETY: the first reading is what the next one is compared with.
        unsafe { PdhCollectQueryData(query) };
        Some(Self {
            query,
            graphics,
            heat,
        })
    }

    pub fn read(&self) -> Reading {
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return Reading::default();
        }
        let graphics = self.graphics.map(values).filter(|v| !v.is_empty());
        let heat = self.heat.map(values).unwrap_or_default();
        Reading {
            graphics: graphics.map(|v| busiest(&v)),
            heat: warmest(heat.iter().map(|(_, kelvin)| *kelvin)),
        }
    }
}

impl Drop for Sensors {
    fn drop(&mut self) {
        // SAFETY: also ends the counters.
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn values(counter: PDH_HCOUNTER) -> Vec<(String, f64)> {
    let (mut size, mut count) = (0, 0);
    // SAFETY: the first call asks for the size in bytes. The buffer is at least that large and
    // placed right for the items. The names point into the same buffer.
    unsafe {
        let none = std::ptr::null_mut();
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, none);
        if size == 0 {
            return vec![];
        }
        let item = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> =
            Vec::with_capacity((size as usize).div_ceil(item));
        let place = buffer.as_mut_ptr();
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, place) != 0
        {
            return vec![];
        }
        (0..count as usize)
            .map(|i| &*place.add(i))
            .filter(|v| v.FmtValue.CStatus <= 1)
            .map(|v| {
                let len = (0..).take_while(|&n| *v.szName.add(n) != 0).count();
                let name = std::slice::from_raw_parts(v.szName, len);
                (
                    String::from_utf16_lossy(name),
                    v.FmtValue.Anonymous.doubleValue,
                )
            })
            .collect()
    }
}

/// Each app has its own number for each part of the card, such as 3D or video. They add up for
/// each part, and the busiest part says how busy the card is, as in the Task Manager.
fn busiest(all: &[(String, f64)]) -> f32 {
    let mut parts = std::collections::HashMap::<&str, f64>::new();
    for (name, value) in all {
        // pid_123_luid_0x0_0x1_phys_0_eng_0_engtype_3D
        let part = name.find("_luid_").map_or(name.as_str(), |at| &name[at..]);
        *parts.entry(part).or_default() += value;
    }
    parts
        .values()
        .copied()
        .fold(0.0, f64::max)
        .clamp(0.0, 100.0) as f32
}

/// From Kelvin. Some PCs report a fixed or impossible number, which helps nobody.
fn warmest(kelvin: impl Iterator<Item = f64>) -> Option<f32> {
    let heat = kelvin.map(|k| k - 273.15).fold(f64::MIN, f64::max);
    (30.0..115.0).contains(&heat).then_some(heat as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_like_the_task_manager() {
        let v = |name: &str, n| (name.to_string(), n);
        let all = [
            v("pid_1_luid_0_phys_0_eng_0_engtype_3D", 20.0),
            v("pid_2_luid_0_phys_0_eng_0_engtype_3D", 15.0),
            v("pid_2_luid_0_phys_0_eng_1_engtype_Video", 30.0),
        ];
        assert_eq!(busiest(&all), 35.0);
        assert_eq!(busiest(&[]), 0.0);
        assert_eq!(warmest([300.0, 330.15].into_iter()), Some(57.0));
        assert_eq!(warmest([273.15, 290.0].into_iter()), None);
        assert_eq!(warmest([].into_iter()), None);
    }

    #[test]
    #[ignore = "depends on the PC"]
    fn live_sensors() {
        let sensors = Sensors::open().unwrap();
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(700));
            println!("{:?}", sensors.read());
        }
    }
}
