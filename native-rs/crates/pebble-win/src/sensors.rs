// The game strip's readings beyond CPU and memory (native/Sensors.cs), all without administrator rights:
//  - GPU use: the "GPU Engine" performance counters, as Task Manager (3D engines of every process, at most 100%)
//  - GPU temperature: the graphics driver's performance data (D3DKMT, WDDM 2.4+), as Task Manager; dedicated GPUs
//    report it, integrated ones mostly do not
//  - CPU temperature: Windows has no standard reading; some PCs report an ACPI thermal zone, and only a believable
//    one (30–110 °C) is passed on (many report a fixed board value)
// A reading the PC does not give is None, so the strip leaves it out.
use std::ffi::c_void;
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::core::w;

/// One reading; None where this PC does not give it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// GPU use, 0–100, as Task Manager.
    pub gpu: Option<f32>,
    /// The hottest GPU, °C.
    pub gpu_temp: Option<f32>,
    /// The hottest believable thermal zone, °C.
    pub cpu_temp: Option<f32>,
}

/// GPU use is a rate: keep one Sensors and call read() every second or so (like sysinfo::Cpu). Blocking for a few
/// milliseconds (performance counters, the driver): call it from a worker.
pub struct Sensors { query: PDH_HQUERY, gpu: PDH_HCOUNTER, thermal: PDH_HCOUNTER }

// SAFETY: PDH handles are plain handles, usable from any thread (one at a time, which &mut self ensures)
unsafe impl Send for Sensors {}

impl Sensors {
    /// Opens the counters and takes the first sample (the baseline for the first read).
    pub fn new() -> Sensors {
        let mut s = Sensors { query: PDH_HQUERY::default(), gpu: PDH_HCOUNTER::default(), thermal: PDH_HCOUNTER::default() };
        // SAFETY: valid out pointers; a counter that fails to add stays null and reads as nothing
        unsafe {
            if PdhOpenQueryW(None, 0, &mut s.query) == 0 {
                PdhAddEnglishCounterW(s.query, w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage"), 0, &mut s.gpu);
                PdhAddEnglishCounterW(s.query, w!(r"\Thermal Zone Information(*)\Temperature"), 0, &mut s.thermal);
                PdhCollectQueryData(s.query);
            }
        }
        s
    }

    /// The readings since the last call.
    pub fn read(&mut self) -> Reading {
        if !self.query.0.is_null() { unsafe { PdhCollectQueryData(self.query) }; }
        let gpu = values(self.gpu);
        Reading {
            gpu: (!gpu.is_empty()).then(|| gpu.iter().sum::<f64>().min(100.0).round() as f32),
            gpu_temp: gpu_temperature(),
            cpu_temp: cpu_temp(&values(self.thermal)),
        }
    }
}

impl Default for Sensors { fn default() -> Self { Sensors::new() } }

impl Drop for Sensors {
    fn drop(&mut self) { if !self.query.0.is_null() { unsafe { PdhCloseQuery(self.query) }; } }
}

/// The hottest believable zone (Kelvin in, °C out): 30–110 °C, as many PCs report a fixed board value.
pub fn cpu_temp(kelvins: &[f64]) -> Option<f32> {
    kelvins.iter().map(|k| k - 273.15).filter(|c| (30.0..=110.0).contains(c)).reduce(f64::max).map(|c| c.round() as f32)
}

/// Every instance's value of a counter (the ones that read cleanly).
fn values(counter: PDH_HCOUNTER) -> Vec<f64> {
    if counter.0.is_null() { return vec![] }
    let (mut size, mut count) = (0u32, 0u32);
    // SAFETY: the first call asks the size; the buffer is u64-aligned and as large as asked
    unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
        if size == 0 { return vec![] }
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(items)) != 0 { return vec![] }
        std::slice::from_raw_parts(items, count as usize).iter().filter(|i| i.FmtValue.CStatus == 0).map(|i| i.FmtValue.Anonymous.doubleValue).collect()
    }
}

// D3DKMT (gdi32), not in the windows crate's Win32 set
#[repr(C)]
struct AdapterInfo { h_adapter: u32, luid: [u32; 2], sources: u32, precise: i32 }
#[repr(C)]
struct EnumAdapters2 { count: u32, adapters: *mut AdapterInfo }
#[repr(C)]
struct QueryAdapterInfo { h_adapter: u32, kind: i32, data: *mut c_void, size: u32 }
/// D3DKMT_ADAPTER_PERFDATA: temperature in tenths of a degree Celsius.
#[repr(C)]
#[derive(Default)]
struct PerfData { physical: u32, mem_freq: u64, mem_freq_max: u64, mem_freq_oc: u64, mem_bandwidth: u64, pcie_bandwidth: u64, fan_rpm: u32, power: u32, temperature: u32, power_override: u8 }
const KMTQAITYPE_ADAPTERPERFDATA: i32 = 62;

windows::core::link!("gdi32.dll" "system" fn D3DKMTEnumAdapters2(e: *mut EnumAdapters2) -> i32);
windows::core::link!("gdi32.dll" "system" fn D3DKMTQueryAdapterInfo(q: *const QueryAdapterInfo) -> i32);
windows::core::link!("gdi32.dll" "system" fn D3DKMTCloseAdapter(h: *const u32) -> i32);

/// The hottest graphics adapter that reports a temperature (°C), or None.
pub fn gpu_temperature() -> Option<f32> {
    let mut e = EnumAdapters2 { count: 0, adapters: std::ptr::null_mut() };
    // SAFETY: the first call counts; the second fills a buffer of that many; each opened adapter is closed
    unsafe {
        if D3DKMTEnumAdapters2(&mut e) != 0 || e.count == 0 { return None }
        let mut list: Vec<AdapterInfo> = (0..e.count).map(|_| AdapterInfo { h_adapter: 0, luid: [0; 2], sources: 0, precise: 0 }).collect();
        e.adapters = list.as_mut_ptr();
        if D3DKMTEnumAdapters2(&mut e) != 0 { return None }
        let mut hottest: Option<f32> = None;
        for a in &list[..(e.count as usize).min(list.len())] {
            let mut perf = PerfData::default();
            let q = QueryAdapterInfo { h_adapter: a.h_adapter, kind: KMTQAITYPE_ADAPTERPERFDATA, data: &mut perf as *mut PerfData as *mut c_void, size: size_of::<PerfData>() as u32 };
            if D3DKMTQueryAdapterInfo(&q) == 0 && (1..1500).contains(&perf.temperature) {
                let c = (perf.temperature as f32 / 10.0).round();
                hottest = Some(hottest.map_or(c, |h| h.max(c)));
            }
            D3DKMTCloseAdapter(&a.h_adapter);
        }
        hottest
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn believable_cpu_temperature() {
        assert_eq!(cpu_temp(&[]), None);
        assert_eq!(cpu_temp(&[300.15]), None, "27 °C: a fixed board value");
        assert_eq!(cpu_temp(&[393.15]), None, "120 °C: not believable");
        assert_eq!(cpu_temp(&[300.0, 333.15, 345.15]), Some(72.0), "the hottest believable zone");
    }

    #[test]
    #[ignore = "prints this PC's GPU use and temperatures"]
    fn live() {
        let mut s = Sensors::new();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let r = s.read();
        println!("sensors: {r:?}");
        if let Some(g) = r.gpu { assert!((0.0..=100.0).contains(&g)) }
    }
}
