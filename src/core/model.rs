use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    System,
    Cpu,
    Motherboard,
    Memory,
    Gpu,
    Storage,
    Network,
    Devices,
    Sound,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::System => "System",
            Category::Cpu => "CPU",
            Category::Motherboard => "Motherboard",
            Category::Memory => "Memory",
            Category::Gpu => "GPU",
            Category::Storage => "Storage",
            Category::Network => "Network",
            Category::Devices => "Devices",
            Category::Sound => "Sound",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    pub category: Category,
    pub entries: Vec<Entry>,
}

impl Section {
    pub fn new(category: Category) -> Self {
        Section {
            category,
            entries: Vec::new(),
        }
    }

    pub fn push(&mut self, label: impl Into<String>, value: impl Into<String>) {
        self.entries.push(Entry {
            label: label.into(),
            value: value.into(),
        });
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Static, one-shot hardware inventory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub sections: Vec<Section>,
    pub captured_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SensorKind {
    Temperature,
    Voltage,
    Fan,
    Power,
    Current,
    Load,
    Frequency,
}

impl SensorKind {
    pub fn unit(self) -> &'static str {
        match self {
            SensorKind::Temperature => "\u{00B0}C",
            SensorKind::Voltage => "V",
            SensorKind::Fan => "RPM",
            SensorKind::Power => "W",
            SensorKind::Current => "A",
            SensorKind::Load => "%",
            SensorKind::Frequency => "GHz",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SensorKind::Temperature => "Temperature",
            SensorKind::Voltage => "Voltage",
            SensorKind::Fan => "Fan",
            SensorKind::Power => "Power",
            SensorKind::Current => "Current",
            SensorKind::Load => "Load",
            SensorKind::Frequency => "Frequency",
        }
    }
}

/// A single live sensor reading at one point in time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensorReading {
    pub name: String,
    pub kind: SensorKind,
    pub unit: String,
    pub value: f32,
}

impl SensorReading {
    pub fn new(name: impl Into<String>, kind: SensorKind, value: f32) -> Self {
        SensorReading {
            name: name.into(),
            kind,
            unit: kind.unit().to_string(),
            value,
        }
    }
}

/// One snapshot of all live sensors.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sample {
    pub timestamp_ms: i64,
    pub sensors: Vec<SensorReading>,
}

/// Tracks min/max/history for a single sensor over time (GUI state).
#[derive(Debug, Clone)]
pub struct SensorTrack {
    pub name: String,
    pub kind: SensorKind,
    pub unit: String,
    pub history: std::collections::VecDeque<f32>,
    pub min: f32,
    pub max: f32,
    pub last: f32,
    pub sum: f64,
    pub count: u64,
}

impl SensorTrack {
    const MAX_HISTORY: usize = 50;

    pub fn new(name: String, kind: SensorKind, unit: String) -> Self {
        SensorTrack {
            name,
            kind,
            unit,
            history: std::collections::VecDeque::new(),
            min: f32::MAX,
            max: f32::MIN,
            last: 0.0,
            sum: 0.0,
            count: 0,
        }
    }

    pub fn push(&mut self, value: f32) {
        self.last = value;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        self.sum += value as f64;
        self.count += 1;
        if self.history.len() >= Self::MAX_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(value);
    }

    pub fn average(&self) -> f32 {
        if self.count == 0 {
            0.0
        } else {
            (self.sum / self.count as f64) as f32
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.2} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_handles_all_units() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.00 KiB");
        assert_eq!(format_bytes(1024 * 1024), "1.00 MiB");
    }

    #[test]
    fn track_tracks_min_max_and_bounds_history() {
        let mut t = SensorTrack::new("cpu".into(), SensorKind::Temperature, "°C".into());
        for i in 0..(SensorTrack::MAX_HISTORY + 50) {
            t.push(i as f32);
        }
        assert_eq!(t.min, 0.0);
        assert_eq!(t.max, (SensorTrack::MAX_HISTORY + 49) as f32);
        assert_eq!(t.history.len(), SensorTrack::MAX_HISTORY);
        assert_eq!(*t.history.front().unwrap(), 50.0);
    }

    #[test]
    fn track_average_is_correct() {
        let mut t = SensorTrack::new("test".into(), SensorKind::Temperature, "°C".into());
        t.push(10.0);
        t.push(20.0);
        t.push(30.0);
        assert!((t.average() - 20.0).abs() < f32::EPSILON);
        assert_eq!(t.count, 3);
    }

    #[test]
    fn json_roundtrip_of_sample() {
        let s = Sample {
            timestamp_ms: 1,
            sensors: vec![SensorReading::new("t", SensorKind::Temperature, 42.5)],
        };
        let text = serde_json::to_string(&s).unwrap();
        let parsed: Sample = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed.sensors[0].value, 42.5);
        assert_eq!(parsed.sensors[0].unit, "°C");
    }
}
