//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use crate::layout::{move_before, Zone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    /// What is playing, for as long as a player is open.
    Media,
    Memory,
    Cpu,
    Gpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Media,
        Island::Memory,
        Island::Cpu,
        Island::Gpu,
        Island::Disk,
        Island::Network,
        Island::Ai,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

/// The islands of one screen: at its left end, in the middle, at its right end.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Zones {
    pub left: Vec<Island>,
    pub middle: Vec<Island>,
    pub right: Vec<Island>,
}
impl Zones {
    fn lists(&mut self) -> [&mut Vec<Island>; 3] {
        [&mut self.left, &mut self.middle, &mut self.right]
    }
    pub fn of(&self, i: Island) -> Zone {
        match () {
            _ if self.left.contains(&i) => Zone::Left,
            _ if self.right.contains(&i) => Zone::Right,
            _ => Zone::Middle,
        }
    }
    /// From left to right.
    pub fn all(&self) -> Vec<Island> {
        [&self.left[..], &self.middle, &self.right].concat()
    }
    /// Move an island into a zone, right before `next` or last. See `move_before` for `shown`.
    pub fn put(&mut self, who: Island, to: Zone, shown: &[Island], next: Option<Island>) {
        let mut lists = self.lists();
        if !lists[to as usize].contains(&who) {
            lists.iter_mut().for_each(|l| l.retain(|i| *i != who));
            lists[to as usize].push(who);
        }
        *lists[to as usize] = move_before(lists[to as usize], shown, who, next);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    /// The bars that dance beside the song.
    pub wave: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    /// The islands that are switched on, and how a screen has them until some are moved there.
    pub order: Vec<Island>,
    /// Where they are on the screens on which they were moved, by `Monitor::key`. Ask `zones`.
    pub screens: BTreeMap<String, Zones>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Islands the bars of the other screens leave out.
    pub main_only: Vec<Island>,
    /// The pill on the main screen. Without it the clock tells what is new there.
    pub main_pill: bool,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    /// The room between two app icons.
    pub app_gap: f32,
    /// How high the island with the apps is.
    pub apps_height: f32,
    /// How high the other islands are. The pill is a little higher.
    pub island_height: f32,
    /// How large everything on the other islands is.
    pub content_percent: u32,
    pub magnify: bool,
    /// How large an app icon gets under the pointer, compared to its usual size.
    pub magnify_percent: u32,
    /// The icons beside it grow as well, less the further away they are.
    pub magnify_beside: bool,
    /// The edge of the island rises around the icon under the pointer, and so do both sides of a folder.
    pub bulge: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    /// Apps kept together behind one button. The key of a folder stands among the pins, those in it do not.
    pub folders: BTreeMap<String, Folder>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub name: String,
    pub apps: Vec<String>,
}

const FOLDER: &str = "folder:";
/// Whether a pin is a folder and not an app.
pub fn is_folder(id: &str) -> bool {
    id.starts_with(FOLDER)
}

impl Bar {
    pub fn folder_of(&self, app: &str) -> Option<&str> {
        self.folders.iter().find(|f| f.1.apps.iter().any(|a| a == app)).map(|f| f.0.as_str())
    }
    /// Put an app into a folder, or into a new one that takes its place on the bar. Returns the folder.
    /// Like everything that moves pins it needs them to be the user's own by now.
    pub fn file_app(&mut self, app: &str, folder: Option<&str>, name: &str) -> String {
        let key = match folder.filter(|f| self.folders.contains_key(*f)) {
            Some(f) => f.to_string(),
            None => (1..).map(|n| format!("{FOLDER}{n}")).find(|k| !self.folders.contains_key(k)).unwrap(),
        };
        let from = self.folder_of(app).map(str::to_string);
        if from.as_ref() == Some(&key) {
            return key;
        }
        let pins = self.pins.get_or_insert_default();
        if !pins.contains(&key) {
            let at = pins.iter().position(|p| p == app || Some(p) == from.as_ref()).map_or(pins.len(), |i| i + 1);
            pins.insert(at, key.clone());
        }
        self.lift_app(app);
        self.folders.entry(key.clone()).or_insert_with(|| Folder { name: name.into(), apps: vec![] }).apps.push(app.into());
        self.drop_empty();
        key
    }
    /// Back to the bar, next to the folder it was in.
    pub fn take_out(&mut self, app: &str) {
        let Some(key) = self.folder_of(app).map(str::to_string) else { return };
        self.lift_app(app);
        let pins = self.pins.get_or_insert_default();
        let at = pins.iter().position(|p| *p == key).map_or(pins.len(), |i| i + 1);
        pins.insert(at, app.into());
        self.drop_empty();
    }
    /// The apps of a folder take its place.
    pub fn dissolve(&mut self, folder: &str) {
        let Some(f) = self.folders.remove(folder) else { return };
        let pins = self.pins.get_or_insert_default();
        let at = pins.iter().position(|p| p == folder).unwrap_or(pins.len());
        pins.retain(|p| p != folder);
        pins.splice(at..at, f.apps);
    }
    /// Off the bar, whether it was there by itself or in a folder.
    pub fn forget_app(&mut self, app: &str) {
        self.lift_app(app);
        self.drop_empty();
    }
    fn lift_app(&mut self, app: &str) {
        self.pins.get_or_insert_default().retain(|p| p != app);
        self.folders.values_mut().for_each(|f| f.apps.retain(|a| a != app));
    }
    /// A folder does not stay empty.
    fn drop_empty(&mut self) {
        self.folders.retain(|_, f| !f.apps.is_empty());
        let folders = &self.folders;
        self.pins.get_or_insert_default().retain(|p| !is_folder(p) || folders.contains_key(p));
    }
    /// What was changed by hand: every app is in one place, and every folder can be reached.
    fn repair_folders(&mut self) {
        let mut seen = std::collections::HashSet::new();
        for f in self.folders.values_mut() {
            f.apps.retain(|a| !is_folder(a) && seen.insert(a.clone()));
        }
        self.folders.retain(|k, f| is_folder(k) && !f.apps.is_empty());
        if let Some(pins) = &mut self.pins {
            pins.retain(|p| if is_folder(p) { self.folders.contains_key(p) } else { !seen.contains(p) });
            pins.extend(self.folders.keys().filter(|k| !pins.contains(k)).cloned().collect::<Vec<_>>());
        }
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
    /// Where the islands of a screen are. Those that are switched off keep their place in it.
    pub fn zones(&self, screen: &str) -> Zones {
        let mut z = self.screens.get(screen).cloned().unwrap_or_default();
        let mut seen = std::collections::HashSet::new();
        z.lists().into_iter().for_each(|l| l.retain(|i| seen.insert(*i)));
        // At the end of the order, the button for the desktop goes to the corner, where Windows has its own.
        let order = match self.order.split_last() {
            Some((Island::ShowDesktop, rest)) if !seen.contains(&Island::ShowDesktop) => {
                z.put(Island::ShowDesktop, Zone::Right, &[], None);
                rest
            }
            _ => &self.order[..],
        };
        // One that is new here comes before the one it precedes in the order.
        for (n, i) in order.iter().enumerate().rev().filter(|(_, i)| !seen.contains(i)) {
            let next = order.get(n + 1).copied();
            z.put(*i, next.map_or(Zone::Middle, |k| z.of(k)), &[], next);
        }
        z
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
    pub const APP_GAP_MIN: f32 = 4.0;
    pub const APP_GAP_MAX: f32 = 32.0;
    pub const HEIGHT_MIN: f32 = 36.0;
    pub const HEIGHT_MAX: f32 = 60.0;
    pub const CONTENT_MIN: u32 = 80;
    pub const CONTENT_MAX: u32 = 130;
    pub const MAGNIFY_MIN: u32 = 110;
    /// Icons are painted with twice the pixels, beyond that they would blur.
    pub const MAGNIFY_MAX: u32 = 200;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    /// Read what the Claude app and Claude Code tell.
    pub claude: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            wave: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps, Ai],
            screens: BTreeMap::new(),
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            main_only: vec![],
            main_pill: true,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            app_gap: 16.0,
            apps_height: 40.0,
            island_height: 40.0,
            content_percent: 100,
            magnify: true,
            magnify_percent: 140,
            magnify_beside: false,
            bulge: true,
            middle_click_closes: false,
            labels: true,
            disk: DiskShows::Free,
            pins: None,
            folders: BTreeMap::new(),
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            tray_pins: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, claude: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.bar.repair_folders();
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        let px = |v: f32, min: f32, max: f32, usual: f32| if v.is_finite() { v.clamp(min, max).round() } else { usual };
        self.bar.icon_size = px(self.bar.icon_size, Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX, 26.0);
        self.bar.app_gap = px(self.bar.app_gap, Bar::APP_GAP_MIN, Bar::APP_GAP_MAX, 16.0);
        self.bar.apps_height = px(self.bar.apps_height, Bar::HEIGHT_MIN, Bar::HEIGHT_MAX, 40.0);
        self.bar.island_height = px(self.bar.island_height, Bar::HEIGHT_MIN, Bar::HEIGHT_MAX, 40.0);
        self.bar.content_percent = self.bar.content_percent.clamp(Bar::CONTENT_MIN, Bar::CONTENT_MAX);
        self.bar.magnify_percent = self.bar.magnify_percent.clamp(Bar::MAGNIFY_MIN, Bar::MAGNIFY_MAX);
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    fn with_pins(pins: &str) -> Bar {
        Bar { pins: Some(pins.split_whitespace().map(String::from).collect()), ..Default::default() }
    }
    fn shown(b: &Bar) -> String {
        let one = |p: &String| b.folders.get(p).map_or(p.clone(), |f| format!("({})", f.apps.join(" ")));
        b.pins.iter().flatten().map(one).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn apps_go_into_folders_and_out_again() {
        let mut b = with_pins("a b c d");
        let one = b.file_app("b", None, "Games");
        assert_eq!((shown(&b).as_str(), b.folders[&one].name.as_str()), ("a (b) c d", "Games"), "it takes the place of the app");
        b.file_app("d", Some(&one), "");
        b.file_app("d", Some(&one), "");
        b.file_app("open", Some(&one), "");
        assert_eq!(shown(&b), "a (b d open) c", "one that was not pinned too");
        assert_eq!((b.folder_of("d"), b.folder_of("a")), (Some(one.as_str()), None));
        let two = b.file_app("d", None, "Tools");
        assert!(two != one && is_folder(&two) && !is_folder("d"));
        assert_eq!(shown(&b), "a (b open) (d) c", "next to the folder it was in");
        b.take_out("open");
        assert_eq!(shown(&b), "a (b) open (d) c");
        b.file_app("d", Some(&one), "");
        assert_eq!(shown(&b), "a (b d) open c", "an empty folder goes");
        b.dissolve(&one);
        assert_eq!((shown(&b).as_str(), b.folders.len()), ("a b d open c", 0));
    }
    #[test]
    fn the_last_one_out_takes_the_place_of_the_folder() {
        let mut b = with_pins("a b c");
        b.file_app("b", None, "");
        b.take_out("b");
        assert_eq!((shown(&b).as_str(), b.folders.len()), ("a b c", 0));
        // Alone in one folder and on to a new one.
        b.file_app("b", None, "");
        b.file_app("b", None, "");
        assert_eq!(shown(&b), "a (b) c");
        b.forget_app("b");
        b.forget_app("a");
        assert_eq!((shown(&b).as_str(), b.folders.len()), ("c", 0));
    }
    #[test]
    fn folders_changed_by_hand_lose_no_app() {
        let c = Config::parse(
            "[bar]\npins = [\"a\", \"b\", \"folder:9\"]\n[bar.folders.\"folder:1\"]\nname = \"x\"\napps = [\"b\", \"c\"]\n[bar.folders.\"folder:2\"]\napps = [\"c\"]\n[bar.folders.odd]\napps = [\"d\"]",
        );
        assert_eq!((shown(&c.bar).as_str(), c.bar.folders.len()), ("a (b c)", 1));
        assert!(Config::parse("[bar]\npins = [\"a\"]").bar.folders.is_empty());
        assert_eq!(Config::parse("").bar.pins, None, "the pins of the taskbar are still followed");
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into(), "b".into()]);
        c.bar.file_app("b", None, "3D");
        let old = Config::parse("[bar]\nall_screens = false").bar;
        assert!(!old.floating_panels && old.main_only.is_empty() && old.main_pill && old.bulge);
        c.bar.main_pill = false;
        c.bar.floating_panels = true;
        (c.bar.magnify_percent, c.bar.magnify_beside, c.bar.bulge) = (165, true, false);
        (c.bar.app_gap, c.bar.apps_height, c.bar.island_height, c.bar.content_percent) = (8.0, 52.0, 44.0, 115);
        c.bar.main_only = vec![Island::Pill, Island::ScreenTime];
        c.bar.screens.insert(r"\\?\DISPLAY#GSM5B7F#5&1&0&UID4352#{e6f0}".into(), Zones { right: vec![Island::Status], ..Default::default() });
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn each_screen_keeps_its_own_arrangement() {
        use Island::*;
        let mut b = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\"]").bar;
        assert_eq!(b.zones("a"), Zones { middle: b.order.clone(), ..Default::default() });
        let mut z = b.zones("a");
        z.put(Status, Zone::Right, &b.order, None);
        z.put(Cpu, Zone::Right, &b.order, Some(Status));
        b.screens.insert("a".into(), z.clone());
        assert_eq!(b.zones("a"), Zones { left: vec![], middle: vec![Pill, Apps], right: vec![Cpu, Status] });
        assert_eq!(b.zones("b").middle, b.order);
        // Off and on again, it is where it was.
        b.order.retain(|i| *i != Cpu);
        assert_eq!(b.zones("a"), z);
        b.order.push(Cpu);
        assert_eq!(b.zones("a"), z);
        // What is new comes beside its neighbour, or last in the middle.
        b.toggle_tray_pin("app:chat:1");
        b.order.push(Disk);
        assert_eq!(b.zones("a"), Zones { left: vec![], middle: vec![Pill, Apps, Disk], right: vec![Cpu, Tray, Status] });
        z.put(Status, Zone::Middle, &b.order, Some(Pill));
        z.put(Cpu, Zone::Left, &b.order, None);
        assert_eq!((z.all(), z.of(Cpu), z.of(Status)), (vec![Cpu, Status, Pill, Apps], Zone::Left, Zone::Middle));
        // The button for the desktop goes to the corner without taking anyone along, unless it stands elsewhere.
        b.order.push(ShowDesktop);
        assert_eq!((b.zones("a").right, b.zones("b").middle.last(), b.zones("b").right), (vec![Cpu, Tray, Status, ShowDesktop], Some(&Disk), vec![ShowDesktop]));
        b.order.rotate_right(1);
        assert_eq!((b.zones("b").middle[0], b.zones("b").right), (ShowDesktop, vec![]));
        // By hand, one can be named twice.
        b.screens.insert("a".into(), Zones { left: vec![Pill, Pill], right: vec![Pill, Apps], ..Default::default() });
        assert_eq!(b.zones("a").all().iter().filter(|i| **i == Pill).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn the_graphics_card_waits_to_be_asked_for() {
        assert!(!Config::default().bar.order.contains(&Island::Gpu));
        let mut c = Config::default();
        c.bar.order.push(Island::Gpu);
        assert_eq!(Config::parse(&toml::to_string(&c).unwrap()).bar.order, c.bar.order);
    }
    #[test]
    fn magnification_keeps_the_old_default_and_its_limits() {
        let percent = |s: &str| Config::parse(s).bar.magnify_percent;
        assert_eq!((percent(""), percent("[bar]\nmagnify_percent = 165")), (140, 165));
        assert_eq!((percent("[bar]\nmagnify_percent = 0"), percent("[bar]\nmagnify_percent = 900")), (110, 200));
        assert_eq!(percent("[bar]\nmagnify_percent = -5"), 140);
    }
    #[test]
    fn sizes_of_the_islands_keep_the_old_defaults_and_their_limits() {
        let sizes = |s: &str| {
            let b = Config::parse(s).bar;
            (b.app_gap, b.apps_height, b.island_height, b.content_percent)
        };
        assert_eq!(sizes("[bar]\nicon_size = 30.0"), (16.0, 40.0, 40.0, 100));
        assert_eq!(sizes("[bar]\napp_gap = 0.0\napps_height = 1.0\nisland_height = -9.0\ncontent_percent = 1"), (4.0, 36.0, 36.0, 80));
        assert_eq!(sizes("[bar]\napp_gap = 999.0\napps_height = 999.0\nisland_height = 999.0\ncontent_percent = 999"), (32.0, 60.0, 60.0, 130));
        assert_eq!(sizes("[bar]\napp_gap = nan\napps_height = inf\nisland_height = nan\ncontent_percent = 100"), (16.0, 40.0, 40.0, 100));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
