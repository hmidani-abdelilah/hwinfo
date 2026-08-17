use crate::core::model::{Sample, SensorKind};

/// A threshold rule evaluated against every sensor reading of a given kind.
#[derive(Debug, Clone)]
pub struct AlertRule {
    /// Only readings of this kind are checked (`None` = every kind).
    pub kind: Option<SensorKind>,
    /// Optional substring the sensor name must contain (empty = any name).
    pub name_contains: String,
    /// Fire when the reading is below this value.
    pub min: Option<f32>,
    /// Fire when the reading is above this value.
    pub max: Option<f32>,
}

/// A single triggered alert produced by [`evaluate`].
#[derive(Debug, Clone)]
pub struct AlertEvent {
    pub sensor: String,
    pub kind: SensorKind,
    pub value: f32,
    pub message: String,
}

/// Runs every rule against every reading and returns the triggered events.
pub fn evaluate(rules: &[AlertRule], sample: &Sample) -> Vec<AlertEvent> {
    let mut events = Vec::new();
    for reading in &sample.sensors {
        for rule in rules {
            if rule.kind.is_some_and(|kind| kind != reading.kind) {
                continue;
            }
            if !rule.name_contains.is_empty() && !reading.name.contains(&rule.name_contains) {
                continue;
            }
            let hit = rule.min.is_some_and(|m| reading.value < m)
                || rule.max.is_some_and(|m| reading.value > m);
            if !hit {
                continue;
            }
            let bounds = match (rule.min, rule.max) {
                (Some(lo), Some(hi)) => format!("outside {lo}..{hi}"),
                (Some(lo), None) => format!("below {lo}"),
                (None, Some(hi)) => format!("above {hi}"),
                (None, None) => "outside configured range".into(),
            };
            events.push(AlertEvent {
                sensor: reading.name.clone(),
                kind: reading.kind,
                value: reading.value,
                message: format!(
                    "{} ({:.2} {}) is {bounds}",
                    reading.name, reading.value, reading.unit
                ),
            });
        }
    }
    events
}

/// Sensible out-of-the-box rules: keep temperatures, voltages, and loads in check.
pub fn default_rules() -> Vec<AlertRule> {
    vec![
        AlertRule {
            kind: Some(SensorKind::Temperature),
            name_contains: String::new(),
            min: None,
            max: Some(90.0),
        },
        AlertRule {
            kind: Some(SensorKind::Voltage),
            name_contains: String::new(),
            min: Some(0.4),
            max: Some(5.0),
        },
        AlertRule {
            kind: Some(SensorKind::Load),
            name_contains: String::new(),
            min: None,
            max: Some(98.0),
        },
        AlertRule {
            kind: Some(SensorKind::Voltage),
            name_contains: "12V".into(),
            min: Some(11.4),
            max: None,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::SensorReading;

    fn sample(sensors: Vec<SensorReading>) -> Sample {
        Sample {
            timestamp_ms: 0,
            sensors,
        }
    }

    #[test]
    fn temperature_over_max_triggers() {
        let rules = vec![AlertRule {
            kind: Some(SensorKind::Temperature),
            name_contains: String::new(),
            min: None,
            max: Some(90.0),
        }];
        let s = sample(vec![SensorReading::new(
            "Core 0",
            SensorKind::Temperature,
            95.0,
        )]);
        let events = evaluate(&rules, &s);
        assert_eq!(events.len(), 1);
        assert!(events[0].message.contains("above 90"));
    }

    #[test]
    fn voltage_within_range_is_silent() {
        let rules = vec![AlertRule {
            kind: Some(SensorKind::Voltage),
            name_contains: String::new(),
            min: Some(3.3),
            max: Some(3.5),
        }];
        let s = sample(vec![
            SensorReading::new("in1", SensorKind::Voltage, 3.4),
            SensorReading::new("in2", SensorKind::Voltage, 3.1),
        ]);
        let events = evaluate(&rules, &s);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].sensor, "in2");
    }

    #[test]
    fn kind_filter_ignores_other_kinds() {
        let rules = vec![AlertRule {
            kind: Some(SensorKind::Temperature),
            name_contains: String::new(),
            min: None,
            max: Some(50.0),
        }];
        let s = sample(vec![SensorReading::new("fan1", SensorKind::Fan, 5000.0)]);
        assert!(evaluate(&rules, &s).is_empty());
    }

    #[test]
    fn name_filter_targets_one_sensor() {
        let rules = vec![AlertRule {
            kind: None,
            name_contains: "Package".into(),
            min: None,
            max: Some(70.0),
        }];
        let s = sample(vec![
            SensorReading::new("Core 0", SensorKind::Temperature, 80.0),
            SensorReading::new("Package id 0", SensorKind::Temperature, 80.0),
        ]);
        let events = evaluate(&rules, &s);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].sensor, "Package id 0");
    }

    #[test]
    fn default_rules_flag_a_hot_system() {
        let s = sample(vec![SensorReading::new(
            "Core 0",
            SensorKind::Temperature,
            96.0,
        )]);
        assert_eq!(evaluate(&default_rules(), &s).len(), 1);
    }

    #[test]
    fn default_rules_flag_high_load() {
        let s = sample(vec![SensorReading::new(
            "CPU Total Load",
            SensorKind::Load,
            99.5,
        )]);
        let events = evaluate(&default_rules(), &s);
        assert_eq!(events.len(), 1);
        assert!(events[0].message.contains("above 98"));
    }

    #[test]
    fn normal_load_does_not_trigger() {
        let s = sample(vec![SensorReading::new(
            "CPU Total Load",
            SensorKind::Load,
            50.0,
        )]);
        assert!(evaluate(&default_rules(), &s).is_empty());
    }

    #[test]
    fn twelve_volt_rail_below_threshold_triggers() {
        let rules = vec![AlertRule {
            kind: Some(SensorKind::Voltage),
            name_contains: "12V".into(),
            min: Some(11.4),
            max: None,
        }];
        let s = sample(vec![SensorReading::new(
            "+12V Rail",
            SensorKind::Voltage,
            11.0,
        )]);
        let events = evaluate(&rules, &s);
        assert_eq!(events.len(), 1);
        assert!(events[0].message.contains("below 11.4"));
    }

    #[test]
    fn twelve_volt_rail_normal_is_silent() {
        let rules = vec![AlertRule {
            kind: Some(SensorKind::Voltage),
            name_contains: "12V".into(),
            min: Some(11.4),
            max: None,
        }];
        let s = sample(vec![SensorReading::new(
            "+12V Rail",
            SensorKind::Voltage,
            12.1,
        )]);
        assert!(evaluate(&rules, &s).is_empty());
    }
}
