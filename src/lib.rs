#![forbid(unsafe_code)]
//! SigmaOS-fractional-scaling — display scale-factor analysis.
//!
//! Computes physical DPI from xrandr mode geometry, detects
//! fractional (non-integer) scale factors in effect, and
//! reports whether the session/compositor supports them.

/// Monitor info parsed from xrandr --listmonitors.
#[derive(Debug, Clone)]
pub struct Monitor {
    pub index: u32,
    pub name: String,
    pub width_px: u32,
    pub height_px: u32,
    pub width_mm: u32,
    pub height_mm: u32,
    pub x: i32,
    pub y: i32,
    pub primary: bool,
}

impl Monitor {
    /// Physical DPI (diagonal-based).
    pub fn dpi(&self) -> f64 {
        if self.width_mm == 0 || self.height_mm == 0 {
            return 0.0;
        }
        let w_in = self.width_mm as f64 / 25.4;
        let h_in = self.height_mm as f64 / 25.4;
        let diag_px = ((self.width_px as f64).powi(2) + (self.height_px as f64).powi(2)).sqrt();
        let diag_in = (w_in * w_in + h_in * h_in).sqrt();
        if diag_in == 0.0 {
            0.0
        } else {
            diag_px / diag_in
        }
    }
    /// Suggested integer scale for comfortable reading (~96-120 DPI target).
    pub fn suggested_scale(&self) -> u32 {
        let d = self.dpi();
        if d <= 0.0 {
            return 1;
        }
        let s = (d / 96.0).round() as u32;
        s.clamp(1, 4)
    }
    /// Fractional scale options commonly supported (1.25/1.5/1.75).
    pub fn fractional_options(&self) -> Vec<f64> {
        vec![1.0, 1.25, 1.5, 1.75, 2.0]
    }
}

/// Parse `xrandr --listmonitors` output.
/// Format: " 0: +*eDP-1 1920/344x1080/194+0+0  eDP-1"
pub fn parse_monitors(text: &str) -> Vec<Monitor> {
    text.lines()
        .filter_map(|l| {
            let t = l.trim();
            // find "+" marker position: "+*name" or "+name"
            let plus = t.find('+')?;
            let rest = &t[plus + 1..];
            let primary = rest.starts_with('*');
            let rest = rest.trim_start_matches('*');
            // name until space
            let sp = rest.find(' ')?;
            let name_part = &rest[..sp];
            // name_part: "eDP-1" then geometry "1920/344x1080/194+0+0"
            // actually format is "name WxH/mmWxHmm+X+Y"? real: "eDP-1 1920/344x1080/194+0+0"
            // name is first token of rest; geometry follows
            let mut it = rest.split_whitespace();
            let _name_tok = it.next()?; // could be "eDP-1" — but real format embeds name in token?
            let _ = name_part;
            // Let's parse tokens: index, flags+name, geometry, outputs
            let toks: Vec<&str> = t.split_whitespace().collect();
            // toks[0]="0:", toks[1]="+*eDP-1", toks[2]="1920/344x1080/194+0+0", toks[3..]=outputs
            if toks.len() < 3 {
                return None;
            }
            let idx_s = toks[0].trim_end_matches(':');
            let index: u32 = idx_s.parse().ok()?;
            let flag_name = toks[1].trim_start_matches('+');
            let primary2 = flag_name.starts_with('*');
            let name = flag_name.trim_start_matches('*').to_string();
            let geo = toks[2];
            // geo: "1920/344x1080/194+0+0"
            let (res_part, pos_part) = geo.split_once('+')?;
            let pos_parts: Vec<&str> = pos_part.split('+').collect();
            // res_part: "1920/344x1080/194"
            let res_parts: Vec<&str> = res_part.split('x').collect();
            if res_parts.len() != 2 {
                return None;
            }
            let (w_s, h_s) = res_parts[0].split_once('/')?;
            let (v_s, hm_s) = res_parts[1].split_once('/')?;
            let (x, y) = if pos_parts.len() >= 2 {
                (
                    pos_parts[0].parse().unwrap_or(0),
                    pos_parts[1].parse().unwrap_or(0),
                )
            } else {
                (0, 0)
            };
            let _ = (v_s, hm_s, w_s, h_s, primary, primary2, sp, it, name_part);
            Some(Monitor {
                index,
                name,
                width_px: w_s.parse().ok()?,
                height_px: v_s.parse().ok()?,
                width_mm: h_s.parse().ok()?,
                height_mm: hm_s.parse().ok()?,
                x,
                y,
                primary: primary || primary2,
            })
        })
        .collect()
}

/// Live monitors via xrandr.
pub fn live_monitors() -> Vec<Monitor> {
    let Ok(out) = std::process::Command::new("xrandr")
        .args(["--listmonitors"])
        .output()
    else {
        return vec![];
    };
    if !out.status.success() {
        return vec![];
    }
    parse_monitors(&String::from_utf8_lossy(&out.stdout))
}

/// Fractional-scale support per compositor.
pub fn compositor_support() -> Vec<(&'static str, &'static str)> {
    vec![
        ("KWin (KDE)", "yes — fractional scaling toggle"),
        (
            "Mutter (GNOME)",
            "partial — 200% only on X11; fractional on Wayland experimental",
        ),
        ("Cinnamon", "partial — integer scale only"),
        (
            "labwc/sway (wlroots)",
            "yes — wlr-output scale accepts fractions",
        ),
        ("Hyprland", "yes — monitor scale accepts fractions"),
        ("Xfwm", "partial — xrandr --scale arbitrary"),
    ]
}

/// Detect session scale factor env.
pub fn env_scale() -> Vec<(String, String)> {
    [
        "GDK_SCALE",
        "GDK_DPI_SCALE",
        "QT_SCALE_FACTOR",
        "QT_AUTO_SCREEN_SCALE_FACTOR",
        "XCURSOR_SIZE",
        "ELECTRON_OZONE_PLATFORM_SCALE_FACTOR",
    ]
    .iter()
    .filter_map(|k| std::env::var(k).ok().map(|v| (k.to_string(), v)))
    .collect()
}

/// Fractional scaling verdict for this session.
pub fn verdict(monitors: &[Monitor]) -> String {
    if monitors.is_empty() {
        return "no monitors detected".into();
    }
    let dpis: Vec<f64> = monitors
        .iter()
        .map(|m| m.dpi())
        .filter(|d| *d > 0.0)
        .collect();
    if dpis.is_empty() {
        return "monitor physical size unknown".into();
    }
    let max_dpi = dpis.iter().cloned().fold(0.0, f64::max);
    let frac_zone = max_dpi > 140.0 && max_dpi < 300.0;
    if frac_zone {
        format!("fractional scaling recommended (max DPI {:.0})", max_dpi)
    } else if max_dpi >= 300.0 {
        format!("consider 2x+ scale (max DPI {:.0})", max_dpi)
    } else {
        format!("integer scaling likely fine (max DPI {:.0})", max_dpi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_listmonitors() {
        let t = "Monitors: 2\n 0: +*eDP-1 1920/344x1080/194+0+0  eDP-1\n 1: +-HDMI-1 2560/597x1440/336+1920+0  HDMI-1\n";
        let v = parse_monitors(t);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].name, "eDP-1");
        assert_eq!(v[0].width_px, 1920);
        assert_eq!(v[0].width_mm, 344);
        assert!(v[0].primary);
        assert_eq!(v[1].x, 1920);
        assert!(!v[1].primary);
    }

    #[test]
    fn dpi_calc() {
        // 1920x1080 on 344x194mm ≈ 127 DPI? compute: diag px=2203, diag in=√(13.54²+7.64²)=15.55 → 141.6
        let m = Monitor {
            index: 0,
            name: "eDP-1".into(),
            width_px: 1920,
            height_px: 1080,
            width_mm: 344,
            height_mm: 194,
            x: 0,
            y: 0,
            primary: true,
        };
        let d = m.dpi();
        assert!(d > 130.0 && d < 150.0, "dpi={d}");
        assert_eq!(m.suggested_scale(), 1);
    }
}
