use crate::core::model::{Category, Section};

pub fn sound_sections() -> Vec<Section> {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    let mut sections = Vec::new();

    let Ok(audio_key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Enum\HDAUDIO",
    ) else {
        return sections;
    };

    for subkey_name in audio_key.enum_keys().filter_map(Result::ok) {
        let Ok(subkey) = audio_key.open_subkey(&subkey_name) else {
            continue;
        };

        let friendly: Result<String, _> = subkey.get_value("FriendlyName");
        let class: Result<String, _> = subkey.get_value("Class");
        match class {
            Result::Ok(ref c) if c == "MEDIA" => {}
            _ => continue,
        }
        let name = match friendly {
            Ok(n) if !n.is_empty() => n,
            _ => continue,
        };

        let hw_id: Result<String, _> = subkey.get_value("HardwareID");
        let driver_desc: Result<String, _> = subkey.get_value("DriverDesc");
        let mfg: Result<String, _> = subkey.get_value("Mfg");

        let mut sec = Section::new(Category::Sound);
        sec.push("Audio Adapter", name);

        if let Result::Ok(hw) = hw_id {
            let first = hw.split(';').next().unwrap_or(&hw);
            sec.push("Hardware ID", first);
        }
        if let Result::Ok(desc) = driver_desc
            && !desc.is_empty()
        {
            sec.push("Description", desc);
        }
        if let Result::Ok(m) = mfg
            && !m.is_empty()
        {
            sec.push("Manufacturer", m);
        }

        if let Result::Ok(drivers_key) = subkey.open_subkey("Drivers") {
            let active: Result<String, _> = drivers_key.get_value("Active");
            if let Result::Ok(driver_name) = active
                && let Result::Ok(driver_key) = drivers_key.open_subkey(&driver_name)
            {
                let drv_desc: Result<String, _> = driver_key.get_value("DriverDesc");
                let drv_mfg: Result<String, _> = driver_key.get_value("ProviderName");
                let drv_ver: Result<String, _> = driver_key.get_value("DriverVersion");

                if let Result::Ok(d) = drv_desc {
                    sec.push("Codec", d);
                }
                if let Result::Ok(m) = drv_mfg {
                    sec.push("Driver Provider", m);
                }
                if let Result::Ok(v) = drv_ver {
                    sec.push("Driver Version", v);
                }
            }
        }

        if !sec.is_empty() {
            sections.push(sec);
        }
    }

    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_sections_returns_vec() {
        let secs = sound_sections();
        assert!(secs.iter().all(|s| s.category == Category::Sound));
    }
}
