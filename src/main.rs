#![forbid(unsafe_code)]
fn main() {
    let mons = fractional_scaling::live_monitors();
    for m in &mons {
        println!(
            "{}: {}x{} @ {}mmx{}mm → {:.1} DPI, suggested scale {}x{}",
            m.name,
            m.width_px,
            m.height_px,
            m.width_mm,
            m.height_mm,
            m.dpi(),
            m.suggested_scale(),
            m.suggested_scale()
        );
    }
    println!("verdict: {}", fractional_scaling::verdict(&mons));
    println!("env scale: {:?}", fractional_scaling::env_scale());
}
