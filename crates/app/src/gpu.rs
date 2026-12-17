//! Picks the graphics chip before Qt starts. Qt WebEngine can't share WebGL pictures with NVIDIA's
//! driver (the ArtCraft apps stay black), so a second chip with a Mesa driver is used when there is one.
//! With NVIDIA alone nothing is changed: those apps then need "In browser".
use std::fs;
use std::path::Path;

/// (kernel driver, PCI address) of every graphics chip
fn chips() -> Vec<(String, String)> {
    let name = |p: &Path| Some(fs::read_link(p).ok()?.file_name()?.to_string_lossy().into_owned());
    let nodes = fs::read_dir("/sys/class/drm").into_iter().flatten().flatten();
    nodes
        .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        .filter_map(|e| Some((name(&e.path().join("device/driver"))?, name(&e.path().join("device"))?)))
        .collect()
}

fn settings(chips: &[(String, String)], mesa: Option<&str>) -> Vec<(&'static str, String)> {
    if !chips.iter().any(|c| c.0 == "nvidia") {
        return vec![];
    }
    let other = chips.iter().find(|c| ["amdgpu", "radeon", "i915", "xe"].contains(&c.0.as_str()));
    match (other, mesa) {
        (Some((_, address)), Some(mesa)) => vec![
            ("DRI_PRIME", format!("pci-{}", address.replace([':', '.'], "_"))),
            ("__EGL_VENDOR_LIBRARY_FILENAMES", mesa.into()),
        ],
        _ => vec![],
    }
}

/// Call before any other thread runs. Settings that are already in the environment win.
pub fn choose() {
    let mesa = ["/usr/share/glvnd/egl_vendor.d/50_mesa.json", "/etc/glvnd/egl_vendor.d/50_mesa.json"];
    let set = settings(&chips(), mesa.into_iter().find(|p| Path::new(p).exists()));
    if set.iter().all(|(k, _)| std::env::var_os(k).is_none()) {
        set.into_iter().for_each(|(k, v)| std::env::set_var(k, v));
    }
}

#[cfg(test)]
mod tests {
    use super::settings;

    #[test]
    fn avoids_nvidia() {
        let chip = |d: &str, a: &str| (d.to_string(), a.to_string());
        let (amd, nv) = (chip("amdgpu", "0000:05:00.0"), chip("nvidia", "0000:01:00.0"));
        assert!(settings(&[amd.clone()], Some("m")).is_empty());
        assert_eq!(settings(&[nv.clone(), amd], Some("m"))[0], ("DRI_PRIME", "pci-0000_05_00_0".into()));
        assert!(settings(&[nv], Some("m")).is_empty());
    }
}
