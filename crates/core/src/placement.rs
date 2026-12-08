//! Where the Windows session window opens: on the monitor, at the spot and size it had when the
//! last session with that host closed (else the last session with any host). Kept in the
//! settings, one entry per host. Pure geometry, so it is tested here; the session window feeds
//! it the live monitor list.

use serde::{Deserialize, Serialize};

/// Screen rectangle in physical pixels, right / bottom exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    fn offset(self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.left + dx, self.top + dy, self.right + dx, self.bottom + dy)
    }

    /// Intersection size with `o`: (width, height), 0 if they don't touch.
    fn overlap_size(&self, o: &Rect) -> (i64, i64) {
        let w = (self.right.min(o.right) - self.left.max(o.left)).max(0) as i64;
        let h = (self.bottom.min(o.bottom) - self.top.max(o.top)).max(0) as i64;
        (w, h)
    }

    /// Area shared with `o` (0 if they don't touch).
    fn overlap(&self, o: &Rect) -> i64 {
        let (w, h) = self.overlap_size(o);
        w * h
    }
}

/// A monitor as the system reports it now.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Stable identity, as in [`WindowPlace::monitor`].
    pub id: String,
    pub rect: Rect,
    pub work: Rect,
    pub primary: bool,
    /// How far the window's invisible resize border may hang over the work area's left, right
    /// and bottom edges (a window snapped to an edge does), in this monitor's pixels.
    pub overhang: i32,
}

/// Where a session window was when it closed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowPlace {
    /// The host of that session, see [`host_key`].
    pub host: String,
    /// The monitor's device interface path: the same across reboots, rearranging and replugging
    /// into the same port. Its GDI name (\\.\DISPLAY2) if that wasn't available.
    pub monitor: String,
    /// That monitor's bounds and work area back then.
    pub monitor_rect: Rect,
    pub work: Rect,
    /// The window when not maximized or fullscreen, screen coordinates.
    pub rect: Rect,
    pub maximized: bool,
}

/// Where to put the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// Index into the monitor list.
    pub monitor: usize,
    /// The window rectangle; None: the default size, centered on that monitor.
    pub rect: Option<Rect>,
    pub maximized: bool,
}

/// A remembered window smaller than this (either way) is not restored.
const MIN_SIZE: i32 = 100;
/// Hosts whose window places are kept (as many as saved hosts).
const KEEP: usize = 20;

/// Which host a place belongs to: the address and port the saved hosts use.
pub fn host_key(addr: &str, port: u16) -> String {
    format!("{addr}:{port}")
}

/// Keeps `place` as its host's newest entry (the list is newest first).
pub fn remember(places: &mut Vec<WindowPlace>, place: WindowPlace) {
    places.retain(|p| p.host != place.host);
    places.insert(0, place);
    places.truncate(KEEP);
}

/// Where the window for a session with `host` opens: where that host's last session window was,
/// else where the last session window was. On the same monitor even if it moved in the layout
/// or changed resolution (shrunk to fit if needed); on the primary monitor, default size, if
/// that monitor is gone. Never off screen. None only if there are no monitors.
pub fn choose(places: &[WindowPlace], host: &str, monitors: &[Monitor]) -> Option<Target> {
    if monitors.is_empty() {
        return None;
    }
    let primary = monitors.iter().position(|m| m.primary).unwrap_or(0);
    let Some(p) = places.iter().find(|p| p.host == host).or(places.first()) else {
        return Some(Target { monitor: primary, rect: None, maximized: false });
    };
    let Some(i) = find_monitor(p, monitors) else {
        return Some(Target { monitor: primary, rect: None, maximized: p.maximized });
    };
    let m = &monitors[i];
    // Same spot relative to the work area (unchanged if the monitor didn't move).
    let rect = p.rect.offset(m.work.left - p.work.left, m.work.top - p.work.top);
    Some(Target { monitor: i, rect: fit(rect, m), maximized: p.maximized })
}

fn find_monitor(p: &WindowPlace, monitors: &[Monitor]) -> Option<usize> {
    let same = |m: &Monitor| !p.monitor.is_empty() && m.id == p.monitor;
    // Two with one id (a cloned output): the one in the same spot.
    let by_id = monitors.iter().position(|m| same(m) && m.rect == p.monitor_rect).or_else(|| monitors.iter().position(same));
    if by_id.is_some() {
        return by_id;
    }
    // Its id changed (another port, driver update) or another monitor took its place: the one
    // the window overlaps significantly. A window snapped on an unplugged monitor with only its
    // resize overhang (e.g. 8 px) touching an adjacent monitor must fall back to primary instead.
    let win_area = (p.rect.width().max(0) as i64) * (p.rect.height().max(0) as i64);
    let (i, area) = monitors
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let (iw, ih) = m.rect.overlap_size(&p.rect);
            let area = iw * ih;
            let mon_area = (m.rect.width().max(0) as i64) * (m.rect.height().max(0) as i64);
            let significant = iw > 64 && ih > 64 && (area * 5 >= win_area || area * 5 >= mon_area);
            significant.then_some((i, area))
        })
        .max_by_key(|&(_, a)| a)?;
    (area > 0).then_some(i)
}

/// Moves (and shrinks if needed) `r` onto the monitor's work area, give or take the invisible
/// border; its top edge (our title bar) stays inside. A rectangle nowhere near the work area
/// is centered on it. None if `r` is too small to be a real window.
fn fit(r: Rect, m: &Monitor) -> Option<Rect> {
    let o = m.overhang.max(0);
    let area = Rect::new(m.work.left - o, m.work.top, m.work.right + o, m.work.bottom + o);
    if r.width() < MIN_SIZE || r.height() < MIN_SIZE || area.width() < MIN_SIZE || area.height() < MIN_SIZE {
        return None;
    }
    let (w, h) = (r.width().min(area.width()), r.height().min(area.height()));
    let (x, y) = if r.overlap(&m.work) > 0 {
        (r.left, r.top)
    } else {
        (m.work.left + (m.work.width() - w) / 2, m.work.top + (m.work.height() - h) / 2)
    };
    let left = x.clamp(area.left, area.right - w);
    let top = y.clamp(area.top, area.bottom - h);
    Some(Rect::new(left, top, left + w, top + h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const O: i32 = 8;

    fn mon(id: &str, rect: Rect, taskbar: i32, primary: bool) -> Monitor {
        let work = Rect::new(rect.left, rect.top, rect.right, rect.bottom - taskbar);
        Monitor { id: id.into(), rect, work, primary, overhang: O }
    }

    /// 2560x1440 primary with a taskbar, 1920x1080 on its right without one.
    fn desk() -> Vec<Monitor> {
        vec![
            mon("A", Rect::new(0, 0, 2560, 1440), 48, true),
            mon("B", Rect::new(2560, 0, 4480, 1080), 0, false),
        ]
    }

    fn place(host: &str, m: &Monitor, rect: Rect, maximized: bool) -> WindowPlace {
        WindowPlace { host: host.into(), monitor: m.id.clone(), monitor_rect: m.rect, work: m.work, rect, maximized }
    }

    #[test]
    fn nothing_remembered_opens_on_primary() {
        let mut d = desk();
        d.swap(0, 1);
        assert_eq!(choose(&[], "mac:7878", &d), Some(Target { monitor: 1, rect: None, maximized: false }));
        assert_eq!(choose(&[], "mac:7878", &[]), None);
    }

    #[test]
    fn same_monitor_same_spot() {
        let d = desk();
        let r = Rect::new(2700, 100, 4000, 900);
        let t = choose(&[place("mac:7878", &d[1], r, false)], "mac:7878", &d).unwrap();
        assert_eq!(t, Target { monitor: 1, rect: Some(r), maximized: false });
    }

    #[test]
    fn snapped_window_hanging_over_the_edge_is_kept() {
        let d = desk();
        // Snapped to the left half of B: the invisible border hangs over left, right and bottom.
        let r = Rect::new(2560 - 7, 0, 2560 + 960 + 7, 1080 + 7);
        let t = choose(&[place("mac:7878", &d[1], r, false)], "mac:7878", &d).unwrap();
        assert_eq!(t.rect, Some(r));
    }

    #[test]
    fn maximized_is_kept() {
        let d = desk();
        let r = Rect::new(2700, 100, 4000, 900);
        let t = choose(&[place("mac:7878", &d[1], r, true)], "mac:7878", &d).unwrap();
        assert_eq!(t, Target { monitor: 1, rect: Some(r), maximized: true });
    }

    #[test]
    fn monitor_moved_in_the_layout() {
        let d = desk();
        let p = place("mac:7878", &d[1], Rect::new(2700, 100, 4000, 900), false);
        // B now sits left of A, a bit lower.
        let moved = vec![d[0].clone(), mon("B", Rect::new(-1920, 200, 0, 1280), 0, false)];
        let t = choose(&[p], "mac:7878", &moved).unwrap();
        assert_eq!(t, Target { monitor: 1, rect: Some(Rect::new(-1780, 300, -480, 1100)), maximized: false });
    }

    #[test]
    fn monitor_shrank_window_is_fitted() {
        let d = desk();
        let p = place("mac:7878", &d[1], Rect::new(2600, 50, 4400, 1050), false);
        // B went from 1920x1080 to 1280x720.
        let small = vec![d[0].clone(), mon("B", Rect::new(2560, 0, 3840, 720), 0, false)];
        let r = choose(&[p], "mac:7878", &small).unwrap().rect.unwrap();
        assert_eq!((r.width(), r.height()), (1280 + 2 * O, 720 + O));
        assert_eq!((r.left, r.top), (2560 - O, 0));
    }

    #[test]
    fn snapped_window_overhang_on_unplugged_monitor_falls_back_to_primary() {
        let d = desk();
        // Snapped to the left half of B: 8 px resize border overhangs into A.
        let p = place("mac:7878", &d[1], Rect::new(2560 - 8, 0, 2560 + 960 + 8, 1080 + 8), false);
        let t = choose(&[p], "mac:7878", &d[..1]).unwrap();
        assert_eq!(t, Target { monitor: 0, rect: None, maximized: false });
    }

    #[test]
    fn unplugged_monitor_falls_back_to_primary() {
        let d = desk();
        let p = place("mac:7878", &d[1], Rect::new(2700, 100, 4000, 900), true);
        let t = choose(&[p], "mac:7878", &d[..1]).unwrap();
        assert_eq!(t, Target { monitor: 0, rect: None, maximized: true });
    }

    #[test]
    fn new_id_same_place_is_still_used() {
        let d = desk();
        let r = Rect::new(2700, 100, 4000, 900);
        let p = place("mac:7878", &d[1], r, false);
        let renamed = vec![d[0].clone(), mon("B2", d[1].rect, 0, false)];
        assert_eq!(choose(&[p], "mac:7878", &renamed).unwrap(), Target { monitor: 1, rect: Some(r), maximized: false });
    }

    #[test]
    fn off_screen_rect_is_pulled_back() {
        let d = desk();
        // Mostly below and right of B (dragged off the edge).
        let p = place("mac:7878", &d[1], Rect::new(4000, 900, 5000, 1700), false);
        let r = choose(&[p], "mac:7878", &d).unwrap().rect.unwrap();
        assert_eq!(r, Rect::new(4480 + O - 1000, 1080 + O - 800, 4480 + O, 1080 + O));
        // The title bar is never above the work area.
        let p = place("mac:7878", &d[0], Rect::new(100, -300, 900, 300), false);
        assert_eq!(choose(&[p], "mac:7878", &d).unwrap().rect.unwrap().top, 0);
    }

    #[test]
    fn rect_away_from_its_monitor_is_centered_on_it() {
        let d = desk();
        // Remembered as on B but the rectangle lies on A (maximized window moved across).
        let p = place("mac:7878", &d[1], Rect::new(100, 100, 1100, 700), true);
        let t = choose(&[p], "mac:7878", &d).unwrap();
        assert_eq!(t.monitor, 1);
        assert_eq!(t.rect, Some(Rect::new(2560 + 460, 240, 2560 + 1460, 840)));
    }

    #[test]
    fn tiny_rect_uses_default_size() {
        let d = desk();
        let p = place("mac:7878", &d[1], Rect::new(2700, 100, 2750, 130), false);
        assert_eq!(choose(&[p], "mac:7878", &d).unwrap(), Target { monitor: 1, rect: None, maximized: false });
    }

    #[test]
    fn per_host_with_latest_as_fallback() {
        let d = desk();
        let on_b = Rect::new(2700, 100, 4000, 900);
        let on_a = Rect::new(200, 200, 1400, 900);
        let mut places = Vec::new();
        remember(&mut places, place("mini:7878", &d[0], on_a, false));
        remember(&mut places, place("mbp:7878", &d[1], on_b, false));
        assert_eq!(choose(&places, "mini:7878", &d).unwrap().rect, Some(on_a));
        assert_eq!(choose(&places, "mbp:7878", &d).unwrap().rect, Some(on_b));
        // A host never seen before: where the last session window was.
        assert_eq!(choose(&places, "new:7878", &d).unwrap().rect, Some(on_b));
    }

    #[test]
    fn remember_keeps_one_per_host_newest_first() {
        let d = desk();
        let mut places = Vec::new();
        for i in 0..30 {
            remember(&mut places, place(&format!("h{i}:1"), &d[0], Rect::new(0, 0, 500, 500), false));
        }
        remember(&mut places, place("h29:1", &d[1], Rect::new(2600, 0, 3100, 500), true));
        assert_eq!(places.len(), KEEP);
        assert_eq!(places[0].host, "h29:1");
        assert!(places[0].maximized);
        assert_eq!(places.iter().filter(|p| p.host == "h29:1").count(), 1);
        assert_eq!(places[1].host, "h28:1");
    }

    #[test]
    fn two_monitors_with_one_id_pick_the_same_spot() {
        let d = desk();
        let twins = vec![mon("T", d[0].rect, 48, true), mon("T", d[1].rect, 0, false)];
        let r = Rect::new(2700, 100, 4000, 900);
        let t = choose(&[place("mac:7878", &twins[1], r, false)], "mac:7878", &twins).unwrap();
        assert_eq!(t.monitor, 1);
    }

    #[test]
    fn settings_without_places_still_load() {
        let s: crate::config::Settings = serde_json::from_str(r#"{"fps": 60}"#).unwrap();
        assert!(s.window_places.is_empty());
        let d = desk();
        let p = place("mac:7878", &d[1], Rect::new(2700, 100, 4000, 900), true);
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<WindowPlace>(&json).unwrap(), p);
    }
}
