//! Decisions about screens (which mode, which ones are on, what mirrors what, EDID names), kept free of the
//! compositor so they are unit tested and shared with the Settings app.
use serde::{Deserialize, Serialize};

use crate::Monitor;

/// One mode a screen offers.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DisplayMode {
    pub width: i32,
    pub height: i32,
    /// Hz
    pub refresh: f64,
    /// The one the screen itself recommends.
    #[serde(default)]
    pub preferred: bool,
}

/// What a connected screen is used for.
#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    /// Part of the desktop.
    On,
    Off,
    /// Shows the picture of the screen with this name.
    Mirror(String),
}

fn find<'a>(cfgs: &'a [Monitor], name: &str) -> Option<&'a Monitor> {
    cfgs.iter().find(|m| m.name == name)
}

/// The mode to use: the configured size at the nearest refresh rate (without a rate: the preferred mode if it has that
/// size, else the fastest one). No entry, no size, or a size the screen does not offer (another screen on that
/// connector, a mode that is gone after a replug): the preferred mode. None only when there are no modes at all.
pub fn pick_mode(modes: &[DisplayMode], cfg: Option<&Monitor>) -> Option<usize> {
    let preferred = modes.iter().position(|m| m.preferred).unwrap_or(0);
    let wanted = cfg.and_then(|c| {
        let same = || modes.iter().enumerate().filter(|(_, m)| (m.width, m.height) == (c.width, c.height));
        match c.refresh.filter(|r| r.is_finite() && *r > 0.0) {
            Some(want) => same().min_by(|a, b| (a.1.refresh - want).abs().total_cmp(&(b.1.refresh - want).abs())),
            None => same().find(|(_, m)| m.preferred).or_else(|| same().reduce(|a, b| if b.1.refresh > a.1.refresh { b } else { a })),
        }
        .map(|(i, _)| i)
    });
    (!modes.is_empty()).then(|| wanted.unwrap_or(preferred))
}

/// The role of every connected screen, in the order given. At least one is always `On`: when the config turns all of
/// them off (e.g. the only enabled one was unplugged) the built-in screen, else the first, is used anyway. Mirroring
/// needs a source that is itself part of the desktop; otherwise the screen is used normally.
pub fn roles(connected: &[String], cfgs: &[Monitor]) -> Vec<Role> {
    let off = |n: &str| find(cfgs, n).is_some_and(|m| m.disabled);
    let source = |n: &str| {
        let s = find(cfgs, n)?.mirror.as_deref()?;
        (s != n && !off(s) && connected.iter().any(|c| c == s)).then(|| s.to_string())
    };
    let mut roles: Vec<Role> = connected
        .iter()
        .map(|n| match source(n) {
            _ if off(n) => Role::Off,
            // a mirror of a mirror (or two mirroring each other) has nothing to show
            Some(s) if source(&s).is_none() => Role::Mirror(s),
            _ => Role::On,
        })
        .collect();
    if !roles.contains(&Role::On) && !roles.is_empty() {
        roles[connected.iter().position(|n| built_in(n)).unwrap_or(0)] = Role::On;
    }
    roles
}

/// A laptop's own panel, by its connector name.
pub fn built_in(name: &str) -> bool {
    ["eDP", "LVDS", "DSI"].iter().any(|p| name.starts_with(p))
}

fn all_off(connected: &[String], cfgs: &[Monitor]) -> bool {
    !connected.is_empty() && connected.iter().all(|n| find(cfgs, n).is_some_and(|m| m.disabled))
}

/// Would going from `old` to `new` turn off the last screen that is on? (Not when `old` already had them all off: that
/// is a laptop whose external screen was unplugged, and unrelated changes must still be accepted.)
pub fn turns_off_last(connected: &[String], old: &[Monitor], new: &[Monitor]) -> bool {
    all_off(connected, new) && !all_off(connected, old)
}

/// Does going from `old` to `new` change the mode or role of a connected screen (so it could go black and the user
/// should confirm it)? Scale and position are safe.
pub fn needs_confirm(screens: &[(String, Vec<DisplayMode>)], old: &[Monitor], new: &[Monitor]) -> bool {
    let names: Vec<String> = screens.iter().map(|s| s.0.clone()).collect();
    let (a, b) = (roles(&names, old), roles(&names, new));
    screens.iter().zip(a.iter().zip(&b)).any(|((name, modes), (ra, rb))| {
        ra != rb || (*rb != Role::Off && pick_mode(modes, find(old, name)) != pick_mode(modes, find(new, name)))
    })
}

/// Fit a picture of size `src` into `dst` without distorting it: (factor, x, y, width, height), centred, black bars around.
pub fn letterbox(src: (i32, i32), dst: (i32, i32)) -> (f64, i32, i32, i32, i32) {
    let (sw, sh) = (src.0.max(1) as f64, src.1.max(1) as f64);
    let f = (dst.0.max(1) as f64 / sw).min(dst.1.max(1) as f64 / sh);
    let (w, h) = ((sw * f).round() as i32, (sh * f).round() as i32);
    (f, (dst.0 - w) / 2, (dst.1 - h) / 2, w, h)
}

/// Who made a screen and what it is called, from its EDID (empty strings: not known).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edid {
    pub make: String,
    pub model: String,
    pub serial: String,
}

/// Read the names out of an EDID blob (the 128-byte base block). None when it is not one.
pub fn parse_edid(b: &[u8]) -> Option<Edid> {
    if b.len() < 128 || b[..8] != [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0] {
        return None;
    }
    let id = u16::from_be_bytes([b[8], b[9]]);
    let pnp: String = [10, 5, 0].iter().map(|s| ((id >> s) & 31) as u8).map(|c| if (1..=26).contains(&c) { (b'A' + c - 1) as char } else { '?' }).collect();
    let text = |tag: u8| {
        (54..126).step_by(18).map(|o| &b[o..o + 18]).filter(|d| d[..3] == [0, 0, 0] && d[3] == tag).find_map(|d| {
            let s: String = d[5..].iter().take_while(|&&c| c != b'\n' && c != 0).filter(|c| (0x20..0x7f).contains(*c)).map(|&c| c as char).collect();
            let s = s.trim().to_string();
            (!s.is_empty()).then_some(s)
        })
    };
    let code = u16::from_le_bytes([b[10], b[11]]);
    let number = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
    Some(Edid {
        make: vendor(&pnp).map_or(pnp, str::to_string),
        // laptop panels have no name, often only free text (the panel's part number)
        model: text(0xfc).or_else(|| text(0xfe)).unwrap_or_else(|| format!("0x{code:04X}")),
        serial: text(0xff).unwrap_or_else(|| if number == 0 { String::new() } else { number.to_string() }),
    })
}

/// The common vendors by their three-letter PNP id (the full registry is a 2500-line table).
fn vendor(pnp: &str) -> Option<&'static str> {
    Some(match pnp {
        "ACI" | "AUS" => "ASUS",
        "ACR" => "Acer",
        "AOC" => "AOC",
        "APP" => "Apple",
        "AUO" => "AU Optronics",
        "BNQ" => "BenQ",
        "BOE" => "BOE",
        "CMN" => "Chimei Innolux",
        "CSO" => "CSOT",
        "DEL" => "Dell",
        "EIZ" | "ENC" => "EIZO",
        "FUS" => "Fujitsu",
        "GBT" => "Gigabyte",
        "GSM" | "LGD" => "LG",
        "HPN" | "HWP" => "HP",
        "IVM" => "Iiyama",
        "IVO" => "InfoVision",
        "LEN" => "Lenovo",
        "MSI" => "MSI",
        "NEC" => "NEC",
        "PHL" => "Philips",
        "SAM" | "SDC" => "Samsung",
        "SHP" => "Sharp",
        "SNY" => "Sony",
        "VSC" => "ViewSonic",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: i32, height: i32, refresh: f64) -> DisplayMode {
        DisplayMode { width, height, refresh, preferred: false }
    }

    fn modes() -> Vec<DisplayMode> {
        vec![mode(1920, 1080, 60.0), mode(1920, 1080, 144.0), mode(1920, 1080, 59.94), DisplayMode { preferred: true, ..mode(2560, 1440, 60.0) }, mode(2560, 1440, 165.0)]
    }

    fn want(width: i32, height: i32, refresh: Option<f64>) -> Monitor {
        Monitor { name: "DP-1".into(), width, height, refresh, ..Default::default() }
    }

    fn off(name: &str) -> Monitor {
        Monitor { name: name.into(), disabled: true, ..Default::default() }
    }

    fn mirror(name: &str, of: &str) -> Monitor {
        Monitor { name: name.into(), mirror: Some(of.into()), ..Default::default() }
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn mode_choice() {
        let m = modes();
        assert_eq!(pick_mode(&m, None), Some(3));
        assert_eq!(pick_mode(&m, Some(&want(1920, 1080, Some(60.0)))), Some(0));
        assert_eq!(pick_mode(&m, Some(&want(1920, 1080, Some(59.9)))), Some(2));
        assert_eq!(pick_mode(&m, Some(&want(1920, 1080, Some(150.0)))), Some(1));
        // no rate: the preferred mode when it is that size, else the fastest
        assert_eq!(pick_mode(&m, Some(&want(2560, 1440, None))), Some(3));
        assert_eq!(pick_mode(&m, Some(&want(1920, 1080, None))), Some(1));
        assert_eq!(pick_mode(&m, Some(&want(1920, 1080, Some(f64::NAN)))), Some(1));
    }

    #[test]
    fn a_mode_that_is_gone_or_nonsense_becomes_the_preferred_one() {
        let m = modes();
        assert_eq!(pick_mode(&m, Some(&want(3840, 2160, Some(60.0)))), Some(3));
        assert_eq!(pick_mode(&m, Some(&want(0, 0, None))), Some(3));
        assert_eq!(pick_mode(&m, Some(&want(-1, 99999, Some(-5.0)))), Some(3));
        // nothing marked as preferred: the first; no modes at all (nested window): none
        assert_eq!(pick_mode(&m[..2], None), Some(0));
        assert_eq!(pick_mode(&[], Some(&want(1920, 1080, None))), None);
    }

    #[test]
    fn one_screen_always_stays_on() {
        let c = names(&["DP-1", "eDP-1"]);
        assert_eq!(roles(&c, &[]), [Role::On, Role::On]);
        assert_eq!(roles(&c, &[off("eDP-1")]), [Role::On, Role::Off]);
        // DP-1 is unplugged: the panel comes back, and goes off again when it returns
        assert_eq!(roles(&names(&["eDP-1"]), &[off("eDP-1")]), [Role::On]);
        assert_eq!(roles(&c, &[off("eDP-1"), off("DP-1")]), [Role::Off, Role::On]);
        assert_eq!(roles(&names(&["DP-1", "DP-2"]), &[off("DP-2"), off("DP-1")]), [Role::On, Role::Off]);
        assert!(roles(&[], &[off("DP-1")]).is_empty());
    }

    #[test]
    fn turning_off_the_last_one_is_refused() {
        let c = names(&["DP-1", "eDP-1"]);
        let one = [off("eDP-1")];
        let both = [off("eDP-1"), off("DP-1")];
        assert!(!turns_off_last(&c, &[], &one));
        assert!(turns_off_last(&c, &one, &both));
        // unplugged: every connected screen is off in the config, other changes are still fine
        assert!(!turns_off_last(&names(&["eDP-1"]), &one, &one));
        assert!(!turns_off_last(&[], &[], &both));
    }

    #[test]
    fn mirroring_needs_a_real_source() {
        let c = names(&["eDP-1", "DP-1", "DP-2"]);
        assert_eq!(roles(&c, &[mirror("DP-1", "eDP-1")])[1], Role::Mirror("eDP-1".into()));
        assert_eq!(roles(&c, &[mirror("DP-1", "HDMI-A-1")])[1], Role::On);
        assert_eq!(roles(&c, &[mirror("DP-1", "DP-1")])[1], Role::On);
        assert_eq!(roles(&c, &[mirror("DP-1", "eDP-1"), off("eDP-1")]), [Role::Off, Role::On, Role::On]);
        // each other, and a chain
        assert_eq!(roles(&c, &[mirror("DP-1", "DP-2"), mirror("DP-2", "DP-1")]), [Role::On, Role::On, Role::On]);
        assert_eq!(roles(&c, &[mirror("DP-1", "DP-2"), mirror("DP-2", "eDP-1")]), [Role::On, Role::On, Role::Mirror("eDP-1".into())]);
    }

    #[test]
    fn only_risky_changes_ask() {
        let s = [("DP-1".to_string(), modes()), ("eDP-1".to_string(), vec![])];
        let scaled = Monitor { scale: 2.0, x: Some(5), ..want(2560, 1440, Some(60.0)) };
        // the same mode written out, and another scale or place
        assert!(!needs_confirm(&s, &[], &[scaled]));
        assert!(needs_confirm(&s, &[], &[want(1920, 1080, None)]));
        assert!(needs_confirm(&s, &[want(1920, 1080, None)], &[]));
        assert!(needs_confirm(&s, &[], &[off("eDP-1")]));
        assert!(needs_confirm(&s, &[], &[mirror("DP-1", "eDP-1")]));
        // a screen that is not connected, or one that stays off
        assert!(!needs_confirm(&s, &[], &[off("HDMI-A-1")]));
        assert!(!needs_confirm(&s, &[off("DP-1")], &[Monitor { disabled: true, ..want(1920, 1080, None) }]));
    }

    #[test]
    fn letterboxing() {
        assert_eq!(letterbox((1920, 1080), (1920, 1080)), (1.0, 0, 0, 1920, 1080));
        assert_eq!(letterbox((1920, 1080), (3840, 2160)), (2.0, 0, 0, 3840, 2160));
        assert_eq!(letterbox((1920, 1200), (1920, 1080)), (0.9, 96, 0, 1728, 1080));
        assert_eq!(letterbox((1000, 500), (1000, 1000)), (1.0, 0, 250, 1000, 500));
        assert!(letterbox((0, 0), (0, 0)).0.is_finite());
    }

    #[test]
    fn edid_names() {
        let mut b = vec![0u8; 128];
        b[..8].copy_from_slice(&[0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0]);
        b[8..10].copy_from_slice(&[0x10, 0xac]); // DEL
        b[10..12].copy_from_slice(&[0x34, 0x12]);
        let e = parse_edid(&b).unwrap();
        assert_eq!((e.make.as_str(), e.model.as_str(), e.serial.as_str()), ("Dell", "0x1234", ""));
        b[72..77].copy_from_slice(&[0, 0, 0, 0xfc, 0]);
        b[77..90].copy_from_slice(b"DELL U2720Q\n ");
        b[90..95].copy_from_slice(&[0, 0, 0, 0xff, 0]);
        b[95..108].copy_from_slice(b"ABC123\n      ");
        let e = parse_edid(&b).unwrap();
        assert_eq!((e.model.as_str(), e.serial.as_str()), ("DELL U2720Q", "ABC123"));
        b[8..10].copy_from_slice(&[0x68, 0x5a]); // not in the table: the id itself
        assert_eq!(parse_edid(&b).unwrap().make, "ZBZ");
        assert_eq!(parse_edid(&b[..100]), None);
        assert_eq!(parse_edid(&[1; 128]), None);
    }

    #[test]
    fn config_round_trip() {
        let toml = r#"
[[monitor]]
name = "eDP-1"
disabled = true
[[monitor]]
name = "DP-1"
mirror = "DP-2"
[[monitor]]
name = "DP-2"
width = 1920
height = 1080
refresh = 59.94
scale = 1.5
"#;
        let c = crate::Config::from_toml(toml).unwrap();
        assert_eq!(c.monitors[0], off("eDP-1"));
        assert_eq!(c.monitors[1], mirror("DP-1", "DP-2"));
        assert_eq!(c.monitors[2], Monitor { name: "DP-2".into(), scale: 1.5, ..want(1920, 1080, Some(59.94)) });
        let text = c.to_toml().unwrap();
        assert_eq!(crate::Config::from_toml(&text).unwrap(), c);
        // the new keys are only written when they are used
        assert_eq!((text.matches("\ndisabled =").count(), text.matches("\nmirror =").count()), (1, 1));
    }
}
