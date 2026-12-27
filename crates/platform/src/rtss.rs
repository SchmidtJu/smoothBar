//! What RivaTuner Statistics Server shows: the temperature of the processor, the load and the temperature of the graphics card.
//!
//! Windows tells the first to nobody without a driver of their own. RivaTuner has one, and leaves the text of its overlay in
//! shared memory. The file of the overlay says which layer of that text has which value.
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

/// While its editor is open, RivaTuner leaves the last text where it is.
const STALE: Duration = Duration::from_secs(5);

/// Only what the overlay has in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// °C.
    pub cpu_temp: Option<f32>,
    /// 0–1.
    pub gpu: Option<f32>,
    pub gpu_temp: Option<f32>,
}

#[derive(Default)]
pub struct Rtss {
    /// The number of the last text, and since when it has been there.
    seen: Option<(u32, Instant)>,
}
impl Rtss {
    pub fn sample(&mut self) -> Shown {
        let now = overlay().filter(|(number, _)| self.fresh(*number, Instant::now()));
        now.and_then(|(_, text)| Some(shown(&layout()?, &text))).unwrap_or_default()
    }
    fn fresh(&mut self, number: u32, now: Instant) -> bool {
        let since = self.seen.filter(|s| s.0 == number).map_or(now, |s| s.1);
        self.seen = Some((number, since));
        now - since < STALE
    }
}

/// The files and the memory are in the code page of the system. All that matters here is the same in Latin-1.
fn latin(b: &[u8]) -> String {
    b.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
}

/// The overlay that is in use.
fn layout() -> Option<String> {
    let dir = PathBuf::from(crate::util::reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Unwinder\RTSS", "InstallDir")?).join(r"Plugins\Client");
    let cfg = latin(&std::fs::read(dir.join("OverlayEditor.cfg")).ok()?);
    Some(latin(&std::fs::read(dir.join("Overlays").join(value(&cfg, "Settings", "Layout")?)).ok()?))
}

/// The text of the overlay and its number, which grows with each new text. See `RTSSSharedMemory.h` in the SDK of RivaTuner.
fn overlay() -> Option<(u32, String)> {
    struct View(HANDLE, MEMORY_MAPPED_VIEW_ADDRESS);
    impl Drop for View {
        fn drop(&mut self) {
            unsafe {
                let _ = UnmapViewOfFile(self.1);
                let _ = CloseHandle(self.0);
            }
        }
    }
    let (view, len) = unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ.0, false, w!("RTSSSharedMemoryV2")).ok()?;
        let view = View(h, MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0));
        let mut m = MEMORY_BASIC_INFORMATION::default();
        if view.1.Value.is_null() || VirtualQuery(Some(view.1.Value), &mut m, size_of_val(&m)) == 0 {
            return None;
        }
        (view, m.RegionSize)
    };
    // Another program writes there, so nothing it says about places is taken for granted.
    let bytes = |at: usize, n: usize| -> Option<Vec<u8>> {
        (at.checked_add(n)? <= len).then(|| {
            let mut b = vec![0u8; n];
            unsafe { std::ptr::copy_nonoverlapping((view.1.Value as *const u8).add(at), b.as_mut_ptr(), n) };
            b
        })
    };
    let number = |i: usize| Some(u32::from_le_bytes(bytes(i * 4, 4)?.try_into().ok()?));
    const OWNER: usize = 256;
    const TEXT: usize = 256 + 256 + 4096 + 262_144;
    const TEXT_LEN: usize = 32_768;
    let (size, first, count) = (number(5)? as usize, number(6)? as usize, number(7)? as usize);
    // The long text is there since version 2.20.
    if number(0)? != u32::from_be_bytes(*b"RTSS") || number(1)? < 0x2_0014 || size < TEXT + TEXT_LEN {
        return None;
    }
    let place = (0..count.min(64)).map(|i| first + i * size).find(|at| bytes(at + OWNER, 256).is_some_and(|b| latin(&b) == "RTSSOverlayEditor"))?;
    Some((number(8)?, latin(&bytes(place + TEXT, TEXT_LEN)?)))
}

fn value<'a>(ini: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut lines = ini.lines().skip_while(|l| l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) != Some(section)).skip(1);
    lines.by_ref().take_while(|l| !l.starts_with('[')).find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
}

/// Without formatting and spaces.
fn plain(s: &str) -> String {
    let mut tag = false;
    s.chars()
        .filter(|c| {
            let was = tag;
            tag = *c == '<' || tag && *c != '>';
            !was && !tag && !c.is_whitespace()
        })
        .collect()
}

/// The values in the `text` that RivaTuner has made of a layout.
fn shown(layout: &str, text: &str) -> Shown {
    let celsius = |id| find(layout, text, id, "°C").filter(|t| (1.0..150.0).contains(t));
    Shown { cpu_temp: celsius("CPU temperature"), gpu: find(layout, text, "GPU1 usage", "%").filter(|v| (0.0..=100.0).contains(v)).map(|v| v / 100.0), gpu_temp: celsius("GPU1 temperature") }
}
/// The value of a source.
/// shortcut: only where the unit stands right behind it, and not before it in its layer. Enough for overlays with a layer for each value.
fn find(layout: &str, text: &str, id: &str, unit: &str) -> Option<f32> {
    let part = |what: &str, n: usize, key: &str| value(layout, &format!("{what}{n}"), key);
    let source = (0..).map_while(|n| part("Source", n, "ID")).position(|i| i == id)?;
    let wanted = plain(&format!("%{}%{unit}", part("Source", source, "Name")?));
    let layer = (0..).map_while(|n| part("Layer", n, "Text")).position(|t| {
        let t = plain(t);
        t.find(&wanted).is_some_and(|at| !t[..at].contains(unit))
    })?;
    let shown = plain(text.split_once(&format!("<L{layer}>"))?.1.split(&format!("<L{}>", layer + 1)).next()?);
    let number = shown.split_once(unit)?.0.rsplit(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-')).next()?;
    number.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    const LAYOUT: &str = "[Settings]\r\nName=\r\n[General]\r\nSources=4\r\n[Source0]\r\nName=CPU usage\r\nID=CPU usage\r\n[Source1]\r\nName=CPU temperature\r\nUnits=°C\r\nID=CPU temperature\r\n\
        [Source2]\r\nName=GPU1 temperature\r\nID=GPU1 temperature\r\n[Source3]\r\nName=GPU1 usage\r\nID=GPU1 usage\r\n\
        [Layer0]\r\nName=\r\nText=CPU\r\n[Layer1]\r\nText=%CPU usage%<S>%<S>\r\n[Layer2]\r\nText=%CPU temperature%<S>°C<S>\r\n\
        [Layer3]\r\nText=%GPU1 usage%<S>%<S>\r\n[Layer4]\r\nText=%GPU1 temperature%<S>°C<S>\r\n";
    const TEXT: &str = "<FNT><S0=150><C1=6991EC><P=-12,0><L0><E=-6,-3><S0><C1>CPU<C><S><P=-24,0><L1><E=-6,-3><S0><C2>15<S>%<S><C><S><P=-18,0><L2><E=-6,-3><S0><C2>78<S>°C<S><C><S>\
        <P=-42,0><L3><C=1C0C0C0><B=0,0><C><E=-7,-3><S0><C2>2<S>%<S><C><S><P=-36,0><L4><E=-6,-3><S0><C2>51<S>°C<S><C><S>";

    #[test]
    fn finds_the_values_in_the_overlay() {
        assert_eq!(shown(LAYOUT, TEXT), Shown { cpu_temp: Some(78.0), gpu: Some(0.02), gpu_temp: Some(51.0) });
        assert_eq!(shown(LAYOUT, &TEXT.replace("78", "78.5")).cpu_temp, Some(78.5));
        // Both in one layer, under a name of its own.
        let one = LAYOUT.replace("Name=CPU temperature", "Name=Heat").replace("%CPU temperature%<S>°C", "CPU %CPU usage% % %Heat% °C %GPU1 temperature% °C");
        assert_eq!(shown(&one, &TEXT.replace("78<S>°C", "CPU 15 % 78 °C 51 °C")).cpu_temp, Some(78.0));
    }
    #[test]
    fn says_nothing_rather_than_something_wrong() {
        assert_eq!(shown("", TEXT), Shown::default());
        assert_eq!(shown(LAYOUT, ""), Shown::default());
        // One that is not in the overlay leaves the others alone.
        assert_eq!(shown(&LAYOUT.replace("ID=CPU temperature", "ID=CPU power"), TEXT), Shown { cpu_temp: None, gpu: Some(0.02), gpu_temp: Some(51.0) });
        // Behind another temperature.
        assert_eq!(shown(&LAYOUT.replace("Text=%CPU temperature%", "Text=%GPU1 temperature%°C %CPU temperature%"), TEXT).cpu_temp, None);
        assert_eq!(shown(LAYOUT, TEXT.split_once("8<S>").unwrap().0), Shown::default());
        for wrong in ["", "N/A", "0", "999", "-5"] {
            assert_eq!(shown(LAYOUT, &TEXT.replace("78", wrong)).cpu_temp, None, "{wrong}");
        }
        for wrong in ["", "N/A", "101", "-1"] {
            assert_eq!(shown(LAYOUT, &TEXT.replace(">2<S>%", &format!(">{wrong}<S>%"))).gpu, None, "{wrong}");
        }
    }
    #[test]
    fn a_text_that_stays_gets_old() {
        let (mut r, t) = (Rtss::default(), Instant::now());
        assert!(r.fresh(7, t) && r.fresh(7, t + Duration::from_secs(4)));
        assert!(!r.fresh(7, t + Duration::from_secs(5)) && !r.fresh(7, t + Duration::from_secs(60)));
        assert!(r.fresh(8, t + Duration::from_secs(61)));
    }
}
